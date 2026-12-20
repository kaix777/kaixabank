//! Kaixabank Launcher (`Kaixabank Launcher.exe`): portable native GUI for launching,
//! configuring presets, hardware recommendations, A/B engine switches, and SDK verification.

#![windows_subsystem = "windows"]

mod budget;
mod config;
mod deps;
mod net;
mod paths;
mod play;
mod profiles;
mod system;
mod texts;
mod ui;

use std::sync::Arc;

use config::{LauncherConfig, pull_f10_changes};
use deps::SdkSnapshot;
use paths::Root;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = Root::discover();

    if args.iter().any(|a| a == "--dry-run") {
        std::process::exit(dry_run(&root));
    }
    if args.iter().any(|a| a == "--version") {
        attach_console();
        println!("Kaixabank Launcher {}", root.version);
        return Ok(());
    }

    let forced_tab = args
        .iter()
        .position(|a| a == "--tab")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<usize>().ok());

    let title = format!("Kaixabank Launcher v{}", root.version);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1260.0, 780.0])
            .with_min_inner_size([980.0, 640.0])
            .with_title(&title)
            .with_icon(Arc::new(ui::window_icon())),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "Kaixabank Launcher",
        options,
        Box::new(move |cc| {
            ui::apply_theme(&cc.egui_ctx);
            Ok(Box::new(ui::KaixabankApp::new(root, forced_tab)))
        }),
    )
}

fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: best-effort attach to parent console for CLI diagnostic flags.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

fn dry_run(root: &Root) -> i32 {
    attach_console();
    let mut cfg = LauncherConfig::load(&root.ini_path());
    pull_f10_changes(&mut cfg, root);
    let sdks = SdkSnapshot::probe(root, false);
    match play::build_launch_plan(root, &cfg, &sdks) {
        Ok(plan) => {
            println!("exe={}", plan.exe.display());
            println!("args={}", plan.args.join(" "));
            for (k, v) in plan.env {
                println!("{k}={v}");
            }
            0
        }
        Err(e) => {
            eprintln!("dry-run error: {e:#}");
            1
        }
    }
}
