//! Coalescing of pre-submission `GRAPHICS` helper command lists
//! (`LARP_COALESCE_SENDS`, default ON; `0`/`off`/`false`/`no` disables).
//!
//! Instead of issuing separate `ExecuteCommandLists` (`vkQueueSubmit` / WDDM
//! submission) calls for `object_send`, `pool_init_send`, `mips_send`,
//! `texture_drain`, and the readback-object upload list in `small_and_heap_send`
//! / `small_send`, they are closed and queued into [`PreludeSends`], then
//! prepended into the submission's main `ExecuteCommandLists` call so the GPU
//! receives one batch instead of several back-to-back submissions.

use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use super::{Host, fail, keep_small, retire, transition};

fn coalesce_sends_for(val: Option<&str>) -> bool {
    !val.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

fn skip_empty_lists_for(val: Option<&str>) -> bool {
    !val.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = coalesce_sends_for(std::env::var("LARP_COALESCE_SENDS").ok().as_deref());
        tracing::info!(
            on,
            "graphics prelude sends coalesced into submission (LARP_COALESCE_SENDS)"
        );
        on
    })
}

/// Whether empty GPU command lists (no draws, dispatches, copies, clears,
/// queries, or barriers) are omitted from `ExecuteCommandLists`
/// (`LARP_SKIP_EMPTY_LISTS`, default ON; `0`/`off`/`false`/`no` disables).
pub(super) fn skip_empty_lists() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = skip_empty_lists_for(std::env::var("LARP_SKIP_EMPTY_LISTS").ok().as_deref());
        tracing::info!(
            on,
            "empty GPU command lists skipped at submission (LARP_SKIP_EMPTY_LISTS)"
        );
        on
    })
}

/// Closed helper command lists built during a `GRAPHICS` submission that will
/// be prepended into its `ExecuteCommandLists` call to avoid separate
/// `ExecuteCommandLists` round-trips.
#[derive(Default)]
pub(super) struct PreludeSends {
    pub(super) lists: Vec<Option<ID3D12CommandList>>,
    /// Loaded mip handles whose upload was deferred in `lists`; notified via
    /// `crate::mips::sent` immediately after `ExecuteCommandLists`.
    pub(super) mips_sent: Vec<u64>,
}

impl PreludeSends {
    pub(super) fn is_empty(&self) -> bool {
        self.lists.is_empty()
    }

    pub(super) fn push(&mut self, list: ID3D12CommandList) {
        self.lists.push(Some(list));
    }

    pub(super) fn defer_mips(&mut self, handle: u64) {
        self.mips_sent.push(handle);
    }

    pub(super) fn prepend_into(&mut self, target: &mut Vec<Option<ID3D12CommandList>>, ends: &mut [usize]) {
        prepend_batch(&mut self.lists, target, ends);
    }

    pub(super) fn finish(&mut self) {
        for handle in self.mips_sent.drain(..) {
            crate::mips::sent(handle);
        }
    }

    /// Submits any accumulated helper lists onto `GRAPHICS` immediately in one
    /// `ExecuteCommandLists` call (used before a `settle()` or when `card_before`
    /// must submit its own graphics lists ahead of the submission).
    pub(super) fn flush(&mut self, host: &Host) {
        if self.is_empty() {
            return;
        }
        crate::submitzones::host(|| {
            // SAFETY: closed lists and our graphics queue.
            unsafe { host.queues[crate::queues::GRAPHICS].ExecuteCommandLists(&self.lists) };
        });
        self.lists.clear();
        host.card_sent(crate::queues::GRAPHICS);
        self.finish();
    }
}

/// Prepends `prefix` to `target` (preserving relative order in both) and
/// shifts every group-end index in `ends` by `prefix.len()`.
fn prepend_batch<T>(prefix: &mut Vec<T>, target: &mut Vec<T>, ends: &mut [usize]) {
    if prefix.is_empty() {
        return;
    }
    let shift = prefix.len();
    target.splice(0..0, prefix.drain(..));
    for end in ends {
        *end += shift;
    }
}

impl Host {
    /// [`Host::texture_send`]'s drain of what the events queued.
    pub(super) fn texture_drain(
        &self,
        number: u64,
        drained: crate::texevents::Drained,
        coalesce: Option<&mut PreludeSends>,
    ) {
        // Slots showing a texture whose memory was released keep it for
        // the lists that may still read them (`crate::texevents::linger`).
        for (handle, hosted) in drained.unbind {
            crate::texevents::linger(handle, hosted, number);
        }
        if !drained.uploads.is_empty() {
            // (Its textures are the title's streamed ones, named by views
            // in heaps: not tracked per flight.)
            self.graphics_send(crate::queues::SEND_EVENT_TEXTURES, |_| false);
            let read = crate::texevents::shader_read();
            let Some((lease, list)) = self.small_list() else {
                fail(format_args!("no host list for the texture events' uploads"));
            };
            let ahead = coalesce.is_none();
            crate::cardzones::layer(&list, ahead, "layer: texture uploads");
            // Each texture moves once to the copy state and once out of it,
            // however many uploads of it the drain has.
            let mut seen = std::collections::BTreeSet::new();
            // (Each with its texture, made here if neither the texture
            // thread nor a slot needed it yet; one the host had no memory
            // for has no copy and no state.)
            let textures: Vec<(&crate::texevents::Hosted, &ID3D12Resource)> = drained
                .uploads
                .iter()
                .map(|u| &*u.hosted)
                .filter(|h| seen.insert(std::ptr::from_ref(*h) as usize))
                .filter_map(|h| Some((h, h.texture(crate::texevents::Maker::Drain)?)))
                .collect();
            let to_copy: Vec<D3D12_RESOURCE_BARRIER> = textures
                .iter()
                .filter(|(h, _)| h.ready())
                .map(|(_, texture)| transition(texture, read, D3D12_RESOURCE_STATE_COPY_DEST))
                .collect();
            let to_read: Vec<D3D12_RESOURCE_BARRIER> =
                textures.iter().map(|(_, texture)| transition(texture, D3D12_RESOURCE_STATE_COPY_DEST, read)).collect();
            // SAFETY: the list's last submission finished; live textures and
            // upload buffers (retired below, held by the drain until then),
            // footprints inside them.
            let sent = unsafe {
                (|| -> windows::core::Result<()> {
                    if !to_copy.is_empty() {
                        list.ResourceBarrier(&to_copy);
                    }
                    for upload in &drained.uploads {
                        let Some((buffer, copies)) = upload.copies() else { continue };
                        let Some(texture) = upload.hosted.made() else { continue };
                        for (subresource, footprint) in copies {
                            let to = D3D12_TEXTURE_COPY_LOCATION {
                                pResource: std::mem::transmute_copy(texture),
                                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: subresource },
                            };
                            let from = D3D12_TEXTURE_COPY_LOCATION {
                                pResource: std::mem::transmute_copy(buffer),
                                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
                            };
                            list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
                        }
                    }
                    if !to_read.is_empty() {
                        list.ResourceBarrier(&to_read);
                    }
                    crate::cardzones::layer_close(&list);
                    if let Some(batch) = coalesce {
                        list.Close()?;
                        batch.push(list.cast()?);
                    } else {
                        crate::submitzones::host(|| -> windows::core::Result<()> {
                            list.Close()?;
                            self.queues[crate::queues::GRAPHICS].ExecuteCommandLists(&[Some(list.cast()?)]);
                            Ok(())
                        })?;
                    }
                    Ok(())
                })()
            };
            if let Err(e) = sent {
                fail(format_args!("the texture events' uploads could not be sent ({e})"));
            }
            for (h, _) in &textures {
                h.set_sent(number);
            }
            keep_small(number, (lease, list), Vec::new());
            if ahead {
                self.card_sent(crate::queues::GRAPHICS);
            }
        }
        // Until this submission has finished (it is counted started).
        for upload in drained.uploads {
            if let Some(buffer) = upload.buffer() {
                retire(buffer);
            }
        }
        for handle in drained.mirrors {
            crate::descriptor::mirror_now(handle);
        }
    }

    /// Ahead of submission `number`'s lists: the uploads of
    /// `crate::texevents` into title texture objects' host copies (the
    /// video planes). One list takes each texture from the layouts the
    /// lists submitted so far left it in to the copy destination layout
    /// where those do not hold a copy's write (`crate::barriers::bracket`),
    /// copies every upload in event order, and takes it back.
    pub(super) fn object_send(&self, number: u64, coalesce: Option<&mut PreludeSends>) {
        let _zone = larp_tracy::zone!("object_send");
        let uploads = crate::texevents::take_objects();
        if uploads.is_empty() {
            return;
        }
        self.graphics_send(crate::queues::SEND_OBJECT_TEXTURES, |t| {
            uploads.iter().any(|u| t.textures.contains_key(&(std::sync::Arc::as_ptr(&u.host) as usize)))
        });
        // Each texture is taken once to the copy layout and once out of it.
        let mut seen = std::collections::BTreeSet::new();
        let mut to_copy = Vec::new();
        let mut back = Vec::new();
        for u in &uploads {
            if !seen.insert(std::sync::Arc::as_ptr(&u.host) as usize) {
                continue;
            }
            let (there, from) = crate::barriers::bracket(&u.host, crate::barriers::ACCESS_COPY_DEST);
            to_copy.extend(there);
            back.extend(from);
        }
        let Some((lease, list)) = self.small_list() else {
            fail(format_args!("no host list for the texture events' uploads into texture objects"));
        };
        let ahead = coalesce.is_none();
        crate::cardzones::layer(&list, ahead, "layer: uploads into texture objects");
        // SAFETY: the list's last submission finished; live textures and
        // upload buffers (retired below, held until then), footprints
        // inside them.
        let sent = unsafe {
            (|| -> windows::core::Result<()> {
                crate::barriers::record_textures(&list, &to_copy);
                for u in &uploads {
                    for &(subresource, footprint) in &u.copies {
                        let to = D3D12_TEXTURE_COPY_LOCATION {
                            pResource: std::mem::transmute_copy(&u.host.texture),
                            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: subresource },
                        };
                        let from = D3D12_TEXTURE_COPY_LOCATION {
                            pResource: std::mem::transmute_copy(&u.buffer),
                            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
                        };
                        list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
                    }
                }
                crate::barriers::record_textures(&list, &back);
                crate::cardzones::layer_close(&list);
                if let Some(batch) = coalesce {
                    list.Close()?;
                    batch.push(list.cast()?);
                } else {
                    crate::submitzones::host(|| -> windows::core::Result<()> {
                        list.Close()?;
                        self.queues[crate::queues::GRAPHICS].ExecuteCommandLists(&[Some(list.cast()?)]);
                        Ok(())
                    })?;
                }
                Ok(())
            })()
        };
        if let Err(e) = sent {
            fail(format_args!("the texture events' uploads into texture objects could not be sent ({e})"));
        }
        keep_small(number, (lease, list), Vec::new());
        if ahead {
            self.card_sent(crate::queues::GRAPHICS);
        }
        // Until this submission has finished (it is counted started).
        for u in uploads {
            retire(u.buffer);
            retire(u.host);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{coalesce_sends_for, prepend_batch, skip_empty_lists_for};

    #[test]
    fn coalesce_sends_defaults_on_and_honors_disable() {
        assert!(coalesce_sends_for(None));
        assert!(coalesce_sends_for(Some("1")));
        assert!(coalesce_sends_for(Some("on")));
        assert!(!coalesce_sends_for(Some("0")));
        assert!(!coalesce_sends_for(Some("off")));
        assert!(!coalesce_sends_for(Some("false")));
        assert!(!coalesce_sends_for(Some("no")));
    }

    #[test]
    fn skip_empty_lists_defaults_on_and_honors_disable() {
        assert!(skip_empty_lists_for(None));
        assert!(skip_empty_lists_for(Some("1")));
        assert!(skip_empty_lists_for(Some("on")));
        assert!(!skip_empty_lists_for(Some("0")));
        assert!(!skip_empty_lists_for(Some("off")));
        assert!(!skip_empty_lists_for(Some("false")));
        assert!(!skip_empty_lists_for(Some("no")));
    }

    #[test]
    fn prepend_batch_preserves_order_and_shifts_ends() {
        let mut prefix: Vec<i32> = Vec::new();
        let mut target = vec![10, 20, 30];
        let mut ends = vec![1, 2];
        prepend_batch(&mut prefix, &mut target, &mut ends);
        assert_eq!(target, vec![10, 20, 30]);
        assert_eq!(ends, vec![1, 2]);

        let mut prefix = vec![1, 2];
        prepend_batch(&mut prefix, &mut target, &mut ends);
        assert!(prefix.is_empty());
        assert_eq!(target, vec![1, 2, 10, 20, 30]);
        assert_eq!(ends, vec![3, 4]);
    }
}
