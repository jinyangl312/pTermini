use eframe::{egui, egui_wgpu::WgpuSetup};
use std::io::Write;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

#[derive(Clone, Copy)]
struct Launch {
    checking: bool,
    software: bool,
}

impl Launch {
    fn failure(self, reason: &str) -> ExitCode {
        let mode = if self.software { "WARP" } else { "automatic" };
        let mut message = format!("pTermini GUI failed (DX12, FXC, {mode}).\n\n{reason}");
        if !self.software {
            message.push_str("\n\nFor software rendering, try pTermini-GUI.exe --software.");
        }
        let log = std::env::temp_dir().join("pTermini-GUI-startup.log");
        if std::fs::write(&log, &message).is_ok() {
            message.push_str(&format!("\n\nLog: {}", log.display()));
        } else {
            message.push_str("\n\nCould not write the startup log.");
        }
        let _ = writeln!(std::io::stderr(), "{message}");
        if !self.checking {
            let wide: Vec<_> = message.encode_utf16().chain([0]).collect();
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    wide.as_ptr(),
                    windows_sys::core::w!("pTermini"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        ExitCode::FAILURE
    }
}

fn panic_reason(message: &str) -> &'static str {
    if message.contains("Invalid surface") || message.contains("Surface::configure") {
        "Display surface unavailable. Start the GUI in an interactive desktop session."
    } else if message.contains("wgpu") || message.contains("WGPU") {
        "Graphics initialization or rendering failed. Check DirectX 12 and the display driver."
    } else {
        "Unexpected application panic."
    }
}

fn failure_reason(error: &eframe::Error) -> &'static str {
    use eframe::egui_wgpu::WgpuError;
    match error {
        eframe::Error::Wgpu(WgpuError::CustomNativeAdapterSelectionError(_)) => {
            "No compatible DirectX 12 software adapter (WARP) is available."
        }
        eframe::Error::Wgpu(WgpuError::RequestAdapterError(_)) => {
            "No compatible DirectX 12 adapter found. Check DirectX and d3dcompiler_47.dll."
        }
        eframe::Error::Wgpu(WgpuError::RequestDeviceError(_)) => {
            "DirectX 12 device creation failed."
        }
        eframe::Error::Wgpu(_) => {
            "Could not create the display surface. Use an interactive desktop session."
        }
        eframe::Error::AppCreation(_) => "Application initialization failed.",
        _ => "Could not run the window event loop. Use an interactive desktop session.",
    }
}

fn options(software: bool) -> eframe::NativeOptions {
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 760.0])
            .with_min_inner_size([810.0, 680.0])
            .with_icon(crate::icon()),
        ..Default::default()
    };
    if let WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        let descriptor = &mut setup.instance_descriptor;
        *descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::DX12;
        descriptor.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
        if software {
            setup.native_adapter_selector = Some(Arc::new(|adapters, surface| {
                adapters
                    .iter()
                    .find(|adapter| {
                        let info = adapter.get_info();
                        info.backend == wgpu::Backend::Dx12
                            && info.device_type == wgpu::DeviceType::Cpu
                            && surface.is_none_or(|target| adapter.is_surface_supported(target))
                    })
                    .cloned()
                    .ok_or_else(|| "No compatible DX12 CPU adapter".to_owned())
            }));
        }
    }
    options
}

pub(super) fn run() -> ExitCode {
    let launch = Launch {
        checking: std::env::args_os()
            .skip(1)
            .any(|arg| arg == "--startup-check"),
        software: std::env::args_os().skip(1).any(|arg| arg == "--software"),
    };
    std::panic::set_hook(Box::new(move |info| {
        let reason = panic_reason(info.payload_as_str().unwrap_or_default());
        let line = info.location().map_or(0, |location| location.line());
        let _ = launch.failure(&format!("{reason} (panic line {line})"));
    }));
    let rendered = Arc::new(AtomicBool::new(false));
    let ready = Arc::clone(&rendered);
    let result = eframe::run_native(
        "pTermini",
        options(launch.software),
        Box::new(move |creation| {
            if launch.checking {
                let state = creation
                    .wgpu_render_state
                    .as_ref()
                    .ok_or("Missing renderer")?;
                let info = state.adapter.get_info();
                let _ = writeln!(
                    std::io::stderr(),
                    "Renderer: {:?}, {:?}, {}",
                    info.backend,
                    info.device_type,
                    info.name
                );
                creation.egui_ctx.on_end_pass(
                    "startup-check",
                    Arc::new(move |ctx| {
                        let frame = ctx.cumulative_frame_nr() + 1;
                        if frame >= 2 {
                            ready.store(true, Ordering::Relaxed);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        } else {
                            ctx.request_repaint();
                        }
                    }),
                );
            }
            Ok(Box::new(crate::app::App::new(&creation.egui_ctx)))
        }),
    );
    if let Err(error) = result {
        return launch.failure(failure_reason(&error));
    }
    if launch.checking {
        if !rendered.load(Ordering::Relaxed) {
            return launch.failure("GUI closed before the two-frame startup check completed.");
        }
        let _ = writeln!(std::io::stderr(), "pTermini GUI startup check passed");
    }
    ExitCode::SUCCESS
}
