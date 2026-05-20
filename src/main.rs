#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use regex::Regex;
use sevenz_rust::SevenZReader;
use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([620.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "镜像一键部署",
        options,
        Box::new(|cc| {
            configure_fonts(&cc.egui_ctx);
            Box::new(DeployApp::default())
        }),
    )
}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let font_path = "C:\\Windows\\Fonts\\msyh.ttc";
    if let Ok(data) = std::fs::read(font_path) {
        fonts.font_data.insert(
            "MicrosoftYaHei".to_owned(),
            egui::FontData::from_owned(data),
        );
        fonts
            .families
            .get_mut(&egui::FontFamily::Proportional)
            .unwrap()
            .insert(0, "MicrosoftYaHei".to_owned());
        fonts
            .families
            .get_mut(&egui::FontFamily::Monospace)
            .unwrap()
            .push("MicrosoftYaHei".to_owned());
    } else {
        let fallback = "C:\\Windows\\Fonts\\simsun.ttc";
        if let Ok(data) = std::fs::read(fallback) {
            fonts.font_data.insert(
                "SimSun".to_owned(),
                egui::FontData::from_owned(data),
            );
            fonts
                .families
                .get_mut(&egui::FontFamily::Proportional)
                .unwrap()
                .insert(0, "SimSun".to_owned());
            fonts
                .families
                .get_mut(&egui::FontFamily::Monospace)
                .unwrap()
                .push("SimSun".to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

fn read_menu_entry(dir: &Path) -> String {
    let path = dir.join("menu.config");
    if !path.is_file() {
        return String::new();
    }

    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(_) => return String::new(),
    };
    if bytes.is_empty() {
        return String::new();
    }

    let content = if bytes.starts_with(&[0xFF, 0xFE]) {
        decode_utf16_le(&bytes[2..])
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        decode_utf16_be(&bytes[2..])
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };

    let re = Regex::new(r#"menuentry\s+"([^"]*)""#).unwrap();
    re.captures(&content)
        .and_then(|cap| cap.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default()
}

fn decode_utf16_le(bytes: &[u8]) -> String {
    let mut u16_vec = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        let word = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        u16_vec.push(word);
        i += 2;
    }
    String::from_utf16_lossy(&u16_vec)
}

fn decode_utf16_be(bytes: &[u8]) -> String {
    let mut u16_vec = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        let word = u16::from_be_bytes([bytes[i], bytes[i + 1]]);
        u16_vec.push(word);
        i += 2;
    }
    String::from_utf16_lossy(&u16_vec)
}

fn drive_root(path: &Path) -> Option<PathBuf> {
    path.ancestors().last().map(|p| p.to_path_buf())
}

#[derive(Clone, Debug, Default)]
struct Progress {
    bytes_done: u64,
    total_bytes: u64,
    finished: bool,
}

struct DeployApp {
    image_dir: PathBuf,
    image_name: String,
    log: Arc<Mutex<String>>,
    progress: Arc<Mutex<Progress>>,
    worker_handle: Option<thread::JoinHandle<()>>,
}

impl Default for DeployApp {
    fn default() -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let log = Arc::new(Mutex::new(String::from(
            "云固件镜像一键部署工具\n请选择镜像文件夹，然后点击一键部署即可完成镜像文件解压缩和添加vd配置\n",
        )));
        let mut app = Self {
            image_dir: exe_dir,
            image_name: String::new(),
            log,
            progress: Arc::new(Mutex::new(Progress::default())),
            worker_handle: None,
        };
        app.refresh_image_name();
        app
    }
}

impl DeployApp {
    fn refresh_image_name(&mut self) {
        self.image_name = read_menu_entry(&self.image_dir);
    }

    fn has_menu_config(&self) -> bool {
        self.image_dir.join("menu.config").is_file()
    }

    fn start_deploy(&mut self) {
        if self.worker_handle.is_some() {
            return;
        }
        let image_dir = self.image_dir.clone();
        let progress = Arc::clone(&self.progress);
        let log = Arc::clone(&self.log);

        {
            let mut l = log.lock().unwrap();
            l.clear();
            l.push_str("开始部署...\n");
        }
        {
            let mut p = progress.lock().unwrap();
            *p = Progress::default();
        }

        let handle = thread::spawn(move || {
            let result = run_deploy(&image_dir, &progress, &log);
            let mut p = progress.lock().unwrap();
            p.finished = true;
            let mut l = log.lock().unwrap();
            match result {
                Ok(()) => l.push_str("部署完成\n"),
                Err(e) => l.push_str(&format!("错误: {}\n", e)),
            }
            if image_dir.to_string_lossy().contains(' ') {
                l.push_str("警告：镜像文件夹名称包含空格，可能影响引导识别。\n");
            }
        });
        self.worker_handle = Some(handle);
    }

    fn update_worker(&mut self) {
        if let Some(handle) = self.worker_handle.take() {
            if handle.is_finished() {
                handle.join().ok();
            } else {
                self.worker_handle = Some(handle);
            }
        }
    }
}

impl eframe::App for DeployApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_worker();
        ctx.request_repaint();

        let prog = self.progress.lock().unwrap().clone();
        let log_content = self.log.lock().unwrap().clone();

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical(|ui| {
                ui.heading("镜像一键部署");
                ui.add_space(5.0);

                ui.horizontal(|ui| {
                    ui.label("镜像文件夹：");
                    ui.text_edit_singleline(&mut self.image_dir.display().to_string());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_sized(
                                egui::vec2(100.0, 24.0),
                                egui::Button::new("选择镜像文件夹"),
                            )
                            .clicked()
                        {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                self.image_dir = dir;
                                self.refresh_image_name();
                                // 根据可用性更新日志
                                let mut l = self.log.lock().unwrap();
                                l.clear();
                                if self.has_menu_config() {
                                    l.push_str("点击一键部署开始\n");
                                } else {
                                    // 不可用时保持空（可自定义提示）
                                }
                            }
                        }
                    });
                });

                ui.horizontal(|ui| {
                    ui.label("镜像名称：");
                    ui.label(if self.image_name.is_empty() {
                        "(未识别)"
                    } else {
                        &self.image_name
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let working = self.worker_handle.is_some();
                        let enabled = self.has_menu_config() && !working;
                        let text = if working { "正在部署..." } else { "一键部署" };
                        let button = egui::Button::new(text).min_size(egui::vec2(100.0, 50.0));
                        if ui.add_enabled(enabled, button).clicked() {
                            self.start_deploy();
                        }
                    });
                });

                if prog.total_bytes > 0 {
                    ui.add_space(5.0);
                    let fraction = prog.bytes_done as f32 / prog.total_bytes as f32;
                    ui.add(egui::ProgressBar::new(fraction).show_percentage().animate(true));
                    ui.label(format!(
                        "已解压 {:.1} / {:.1} MB",
                        prog.bytes_done as f64 / 1_048_576.0,
                        prog.total_bytes as f64 / 1_048_576.0
                    ));
                }
            });

            ui.separator();

            egui::ScrollArea::vertical()
                .id_source("log_scroll")
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.label(&log_content);
                });
        });
    }
}

fn run_deploy(
    image_dir: &Path,
    progress: &Arc<Mutex<Progress>>,
    log: &Arc<Mutex<String>>,
) -> Result<(), anyhow::Error> {
    let mut archives: Vec<PathBuf> = vec![];
    for entry in fs::read_dir(image_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() && path.extension().map_or(false, |e| e == "7z") {
            archives.push(path);
        }
    }

    if archives.is_empty() {
        let mut l = log.lock().unwrap();
        l.push_str("没有需要解压的7z文件，跳过解压步骤。\n");
    } else {
        let mut total_unpacked: u64 = 0;
        for arch in &archives {
            let size = get_7z_unpacked_size(arch)?;
            total_unpacked += size;
        }
        {
            let mut p = progress.lock().unwrap();
            p.total_bytes = total_unpacked.max(1);
        }

        for (idx, archive) in archives.iter().enumerate() {
            let file_name = archive.file_name().unwrap().to_string_lossy();
            {
                let mut l = log.lock().unwrap();
                l.push_str(&format!("[{}] 正在解压: {}\n", idx + 1, file_name));
            }

            if let Err(e) = extract_7z_file_with_progress(archive, image_dir, progress) {
                let mut l = log.lock().unwrap();
                l.push_str(&format!("    失败: {}\n", e));
                return Err(e.into());
            }

            {
                let mut l = log.lock().unwrap();
                l.push_str("    完成\n");
            }
        }
    }

    update_vd_config(image_dir)?;
    {
        let mut l = log.lock().unwrap();
        l.push_str("vd.config 已更新\n");
    }

    Ok(())
}

fn get_7z_unpacked_size(path: &Path) -> Result<u64, anyhow::Error> {
    let file = File::open(path)?;
    let file_len = file.metadata()?.len();
    let reader = BufReader::new(file);
    let sz = SevenZReader::new(reader, file_len, sevenz_rust::Password::empty())?;
    let total: u64 = sz
        .archive()
        .files
        .iter()
        .filter_map(|f| if f.has_stream() { Some(f.size()) } else { None })
        .sum();
    Ok(total)
}

fn extract_7z_file_with_progress(
    archive: &Path,
    dest: &Path,
    progress: &Arc<Mutex<Progress>>,
) -> Result<(), anyhow::Error> {
    let file = File::open(archive)?;
    let file_len = file.metadata()?.len();
    let reader = BufReader::new(file);
    let mut sz = SevenZReader::new(reader, file_len, sevenz_rust::Password::empty())?;

    sz.for_each_entries(|entry, reader| {
        let name = entry.name();
        if name.is_empty() {
            return Ok(true);
        }
        let out_path = dest.join(name);
        if entry.is_directory() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_file = File::create(&out_path)?;
            let mut buf = [0u8; 8192];
            loop {
                let n = std::io::Read::read(reader, &mut buf)?;
                if n == 0 {
                    break;
                }
                out_file.write_all(&buf[..n])?;
                let mut p = progress.lock().unwrap();
                p.bytes_done += n as u64;
            }
        }
        Ok(true)
    })?;

    Ok(())
}

fn update_vd_config(image_dir: &Path) -> Result<(), anyhow::Error> {
    let root = drive_root(image_dir)
        .ok_or_else(|| anyhow::anyhow!("无法确定分区根目录"))?;
    let config_path = root.join("vd.config");

    let abs_menu = image_dir.join("menu.config");
    let relative = abs_menu
        .strip_prefix(&root)
        .unwrap_or(&abs_menu)
        .to_string_lossy()
        .replace('/', "\\");
    let include_line = format!("include \\{}", relative);

    let mut content = if config_path.exists() {
        fs::read_to_string(&config_path)?
    } else {
        String::new()
    };

    if content.lines().any(|line| line.trim() == include_line.trim()) {
        return Ok(());
    }

    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(&include_line);
    content.push('\n');

    fs::write(&config_path, content)?;
    Ok(())
}