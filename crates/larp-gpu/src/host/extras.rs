use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::Interface;

use super::{ADAPTER_VENDOR_AMD, Host, MADE, Pool, fail, is_amd_adapter, keep_small, note_buffer, on_wine, retire};

impl Host {
    /// `LARP_SWEEP_SETTLE`: settle all flights before sweeping when running behind
    /// flights (off by default now that heap/descriptor retirement defers in-flight drops;
    /// `1`/`on`/`true`/`yes` enables).
    pub(super) fn sweep_settle() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| parse_sweep_settle(std::env::var("LARP_SWEEP_SETTLE").ok().as_deref()))
    }

    /// Whether to coalesce multi-run copy-queue work into a single list using
    /// `ID3D12GraphicsCommandList7::Barrier` (`LARP_COPY_ENHANCED_BARRIER`).
    /// Off by default on native Windows AMD (`amdxc64.dll` can hang `0x887A0006`
    /// on enhanced global barriers on `COPY` queues); on by default on NVIDIA and Wine.
    pub(super) fn copy_enhanced_barrier_enabled() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| {
            let on = match std::env::var("LARP_COPY_ENHANCED_BARRIER").ok().as_deref().map(str::trim) {
                Some(v) if ["1", "on", "true", "yes"].iter().any(|w| v.eq_ignore_ascii_case(w)) => true,
                Some(v) if ["0", "off", "false", "no"].iter().any(|w| v.eq_ignore_ascii_case(w)) => false,
                _ => !(is_amd_adapter() && !on_wine()),
            };
            tracing::info!(
                on,
                "copy queue: enhanced barriers between overlapping runs (LARP_COPY_ENHANCED_BARRIER)"
            );
            on
        })
    }

    pub(super) fn pool_init_send(
        &self,
        number: u64,
        coalesce: Option<&mut super::coalesce::PreludeSends>,
    ) {
        let textures = crate::poolheap::take_to_init();
        if textures.is_empty() {
            return;
        }
        let _zone = larp_tracy::zone!("pool_init_send");
        let barriers: Vec<crate::barriers::Texture> = textures
            .iter()
            .map(|(t, layout)| crate::barriers::discard_whole(t, *layout))
            .collect();
        let Some((lease, list)) = self.small_list() else {
            fail(format_args!("no host list for the alias pool's initialisations"));
        };
        let ahead = coalesce.is_none();
        crate::cardzones::layer(&list, ahead, "layer: alias pool initialisations");
        // SAFETY: the list's last submission finished; live textures (retired below until
        // this submission finishes).
        let sent = unsafe {
            (|| -> windows::core::Result<()> {
                crate::barriers::record_textures(&list, &barriers);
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
            fail(format_args!("the alias pool's initialisations could not be sent ({e})"));
        }
        keep_small(number, (lease, list), Vec::new());
        if ahead {
            self.card_sent(crate::queues::GRAPHICS);
        }
        static TOTAL: AtomicU64 = AtomicU64::new(0);
        let total = TOTAL.fetch_add(textures.len() as u64, Ordering::Relaxed) + textures.len() as u64;
        tracing::debug!(
            now = textures.len(),
            total,
            submission = number,
            "alias pool: members initialised (discarded) ahead of first use (LARP_ALIAS_INIT=0: off)"
        );
        for (t, _) in textures {
            retire(t);
        }
    }

    pub(crate) fn adapter_ids(&self) -> Option<(u32, u32)> {
        self.adapter
            .as_ref()
            // SAFETY: live DXGI adapter queried for its static vendor/device IDs.
            .and_then(|a| unsafe { a.GetDesc1() }.ok())
            .map(|d| (d.VendorId, d.DeviceId))
    }

    pub(crate) fn adapter_memory(&self) -> u64 {
        self.adapter
            .as_ref()
            // SAFETY: live DXGI adapter queried for dedicated video memory.
            .and_then(|a| unsafe { a.GetDesc1() }.ok())
            .map_or(0, |d| d.DedicatedVideoMemory as u64)
    }

    pub(crate) fn is_amd(&self) -> bool {
        self.adapter_ids().is_some_and(|(vendor, _)| vendor == ADAPTER_VENDOR_AMD)
    }

    pub(crate) fn is_intel(&self) -> bool {
        self.adapter_ids().is_some_and(|(vendor, _)| vendor == 0x8086)
    }

    pub(crate) fn is_rdna3(&self) -> bool {
        self.amd_gen == Some(crate::amdgen::AmdGen::Rdna3)
    }

    #[track_caller]
    pub(crate) fn owned_title_buffer(
        &self,
        size: u64,
        placement: Option<(&ID3D12Heap, u64)>,
    ) -> Option<ID3D12Resource> {
        let device = self.device.cast::<ID3D12Device10>().ok()?;
        let desc = D3D12_RESOURCE_DESC1 {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: size.max(1),
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut buffer: Option<ID3D12Resource> = None;
        // SAFETY: a plain buffer, with a live heap for a placed allocation.
        let made = unsafe {
            if let Some((heap, offset)) = placement {
                device.CreatePlacedResource2(heap, offset, &desc, D3D12_BARRIER_LAYOUT_UNDEFINED, None, None, &mut buffer)
            } else {
                crate::made::at("card buffer", size);
                MADE[4].fetch_add(1, Ordering::Relaxed);
                MADE[5].fetch_add(size, Ordering::Relaxed);
                let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
                device
                    .CreateCommittedResource3(
                        &heap,
                        D3D12_HEAP_FLAG_NONE,
                        &desc,
                        D3D12_BARRIER_LAYOUT_UNDEFINED,
                        None,
                        None,
                        None,
                        &mut buffer,
                    )
                    .map(|()| {
                        if let Some(buffer) = &buffer {
                            crate::hostmem::committed(Pool::Copies, &heap, buffer);
                            crate::residency::set_resource(&self.device, buffer, crate::residency::Priority::Elevated);
                            note_buffer("unordered access", buffer, size);
                        }
                    })
            }
        };
        match made {
            Ok(()) => buffer,
            Err(error) => {
                tracing::warn!(%error, size, placed = placement.is_some(), "host buffers: no GPU-owned title buffer");
                None
            }
        }
    }
}

fn parse_sweep_settle(raw: Option<&str>) -> bool {
    raw.map(str::trim).is_some_and(|v| {
        ["1", "on", "true", "yes"]
            .iter()
            .any(|on| v.eq_ignore_ascii_case(on))
    })
}

#[cfg(test)]
mod tests {
    use super::parse_sweep_settle;

    #[test]
    fn parse_sweep_settle_defaults_off_and_honors_enable_values() {
        assert!(!parse_sweep_settle(None));
        assert!(!parse_sweep_settle(Some("")));
        assert!(parse_sweep_settle(Some("1")));
        assert!(parse_sweep_settle(Some("on")));
        assert!(parse_sweep_settle(Some("TRUE")));
        assert!(parse_sweep_settle(Some(" Yes ")));
        assert!(!parse_sweep_settle(Some("0")));
        assert!(!parse_sweep_settle(Some("off")));
        assert!(!parse_sweep_settle(Some("false")));
        assert!(!parse_sweep_settle(Some("no")));
    }
}
