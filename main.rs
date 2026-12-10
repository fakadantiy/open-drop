use eframe::egui;
use local_ip_address::local_ip;
use qrcode::{Color, QrCode};
use std::fs::File;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use tiny_http::{Header, Response, Server};

struct SharedState {
    file_path: Option<PathBuf>,
}

struct LanDropApp {
    state: Arc<Mutex<SharedState>>,
    local_url: String,
    qr_texture: Option<egui::TextureHandle>,
    current_file_name: Option<String>,
}

impl LanDropApp {
    fn new(cc: &eframe::CreationContext<'_>, state: Arc<Mutex<SharedState>>, port: u16) -> Self {
        let ip = local_ip()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|_| "127.0.0.1".to_string());
        let local_url = format!("http://{}:{}", ip, port);

        let qr_texture = Self::generate_qr_texture(&cc.egui_ctx, &local_url);

        Self {
            state,
            local_url,
            qr_texture,
            current_file_name: None,
        }
    }

    fn generate_qr_texture(ctx: &egui::Context, data: &str) -> Option<egui::TextureHandle> {
        let code = QrCode::new(data.as_bytes()).ok()?;
        let width = code.width();
        let scale = 6;
        let quiet_zone = 2;
        let img_size = (width + quiet_zone * 2) * scale;

        let mut pixels = vec![egui::Color32::WHITE; img_size * img_size];

        for y in 0..width {
            for x in 0..width {
                if code[(x, y)] == Color::Dark {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let px = (x + quiet_zone) * scale + dx;
                            let py = (y + quiet_zone) * scale + dy;
                            pixels[py * img_size + px] = egui::Color32::BLACK;
                        }
                    }
                }
            }
        }

        let image = egui::ColorImage {
            size: [img_size, img_size],
            pixels,
        };

        Some(ctx.load_texture("qr_code", image, egui::TextureOptions::NEAREST))
    }
}

impl eframe::App for LanDropApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // handle file drag-and-drop onto the window
        ctx.input(|i| {
            if !i.raw.dropped_files.is_empty() {
                if let Some(path) = &i.raw.dropped_files[0].path {
                    self.current_file_name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string());
                    if let Ok(mut s) = self.state.lock() {
                        s.file_path = Some(path.clone());
                    }
                }
            }
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(16.0);

                match &self.current_file_name {
                    Some(name) => {
                        ui.label(
                            egui::RichText::new(format!("sharing: {}", name))
                                .size(16.0)
                                .strong(),
                        );
                        ui.add_space(12.0);

                        if let Some(tex) = &self.qr_texture {
                            ui.image((tex.id(), tex.size_vec2()));
                        }

                        ui.add_space(12.0);
                        ui.label(egui::RichText::new(&self.local_url).monospace().size(15.0));
                        ui.add_space(6.0);

                        if ui.button("copy link").clicked() {
                            ui.output_mut(|o| o.copied_text = self.local_url.clone());
                        }
                    }
                    None => {
                        ui.add_space(90.0);
                        ui.label(
                            egui::RichText::new("drop any file here")
                                .size(18.0)
                                .weak(),
                        );
                    }
                }
            });
        });
    }
}

fn start_http_server(state: Arc<Mutex<SharedState>>) -> u16 {
    // port 0 lets the os assign any available port
    let server = Server::http("0.0.0.0:0").expect("failed to start http server");
    let port = server.server_addr().to_ip().unwrap().port();

    thread::spawn(move || {
        for request in server.incoming_requests() {
            let file_path = state.lock().unwrap().file_path.clone();

            if let Some(path) = file_path {
                if let Ok(file) = File::open(&path) {
                    let filename = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("download.bin");

                    let mut response = Response::from_file(file);

                    // forces browsers to download with the original filename
                    if let Ok(header) = Header::from_bytes(
                        &b"Content-Disposition"[..],
                        format!("attachment; filename=\"{}\"", filename).as_bytes(),
                    ) {
                        response.add_header(header);
                    }

                    let _ = request.respond(response);
                    continue;
                }
            }

            let _ = request.respond(
                Response::from_string("no file selected yet").with_status_code(404),
            );
        }
    });

    port
}

fn main() -> eframe::Result<()> {
    let state = Arc::new(Mutex::new(SharedState { file_path: None }));
    let port = start_http_server(Arc::clone(&state));

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([320.0, 360.0])
            .with_resizable(false),
        ..Default::default()
    };

    eframe::run_native(
        "lan drop",
        options,
        Box::new(move |cc| Ok(Box::new(LanDropApp::new(cc, state, port)))),
    )
}