#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod audio;
mod export;
mod model;
mod settings;
mod strings;
use anyhow::Result;
use eframe::egui;
use model::{Block, Project, Take};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
struct App {
    settings: settings::Settings,
    show_settings: bool,
    show_welcome: bool,
    project: Project,
    selected: usize,
    status: String,
    dirty: bool,
    recording: Option<(audio::Recorder, Instant, PathBuf)>,
    devices: Vec<(String, cpal::Device)>,
    device_index: usize,
    playback: Option<(rodio::OutputStream, rodio::Sink)>,
    last_autosave: Instant,
    confirm_close: bool,
    pending_delete_block: Option<usize>,
    pending_delete_take: Option<(usize, usize)>,
    mic_test: Option<(audio::Recorder, PathBuf)>,
    brand_logo: Option<egui::TextureHandle>,
}
impl Default for App {
    fn default() -> Self {
        let settings = settings::Settings::load();
        let mut app = Self {
            show_welcome: settings.first_run,
            settings,
            show_settings: false,
            project: Project::default(),
            selected: 0,
            status: "Pronto".into(),
            dirty: false,
            recording: None,
            devices: audio::Recorder::devices().unwrap_or_default(),
            device_index: 0,
            playback: None,
            last_autosave: Instant::now(),
            confirm_close: false,
            pending_delete_block: None,
            pending_delete_take: None,
            mic_test: None,
            brand_logo: None,
        };
        if !app.settings.last_project.is_empty() {
            let dir = PathBuf::from(&app.settings.last_project);
            if let Ok(project) = Project::load(&dir) {
                app.project = project;
                app.status = "Último projeto reaberto".into();
            }
        }
        app
    }
}
impl App {
    fn current(&self) -> Option<&Block> {
        self.project.blocks.get(self.selected)
    }
    fn arrow_button(ui: &mut egui::Ui, up: bool) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
        let widget_visuals = ui.style().interact(&response);
        ui.painter().rect_filled(rect, 6.0, widget_visuals.bg_fill);
        let center = rect.center();
        let stroke = egui::Stroke::new(2.2_f32, widget_visuals.fg_stroke.color);
        let (a, b, c) = if up {
            (
                center + egui::vec2(-5.0, 2.0),
                center + egui::vec2(0.0, -3.0),
                center + egui::vec2(5.0, 2.0),
            )
        } else {
            (
                center + egui::vec2(-5.0, -2.0),
                center + egui::vec2(0.0, 3.0),
                center + egui::vec2(5.0, -2.0),
            )
        };
        ui.painter().line_segment([a, b], stroke);
        ui.painter().line_segment([b, c], stroke);
        response
    }
    fn begin_record(&mut self) {
        if self.recording.is_some() {
            self.stop_record();
            return;
        }
        if self.playback.is_some() {
            self.stop_playback()
        }
        if self.mic_test.is_some() {
            self.toggle_mic_test();
        }
        match self.current() {
            Some(block) if block.narration => {}
            Some(_) => {
                self.status =
                    "Este bloco está classificado como orientação; marque Narrar para gravá-lo"
                        .into();
                return;
            }
            None => {
                self.status = "Adicione ou importe um bloco antes de gravar".into();
                return;
            }
        }
        let Some((_, dev)) = self.devices.get(self.device_index) else {
            self.status = "Nenhum microfone disponível".into();
            return;
        };
        if self.project.root.is_none() {
            if let Some(dir) = rfd::FileDialog::new()
                .set_title(self.settings.text(
                    "Pasta do projeto",
                    "Project folder",
                    "Carpeta del proyecto",
                ))
                .pick_folder()
            {
                self.project.root = Some(dir)
            } else {
                return;
            }
        }
        let id = self.current().map(|b| b.id).unwrap_or(0);
        let root = self.project.root.as_ref().unwrap().clone();
        let folder = root.join("audio").join(format!("bloco_{id:03}"));
        if let Err(e) = std::fs::create_dir_all(&folder) {
            self.status = format!("Falha ao criar pasta: {e}");
            return;
        }
        let mut n = self.current().map(|b| b.takes.len() + 1).unwrap_or(1);
        let path = loop {
            let candidate = folder.join(format!("take_{n:03}.wav"));
            if !candidate.exists() && !candidate.with_extension("wav.part").exists() {
                break candidate;
            }
            n += 1
        };
        match audio::Recorder::start(dev.clone(), &path) {
            Ok(r) => {
                self.recording = Some((r, Instant::now(), path));
                self.status = "Gravando • F9 para parar".into()
            }
            Err(e) => self.status = format!("Erro de áudio: {e:#}"),
        }
    }
    fn stop_record(&mut self) {
        if let Some((rec, _, _path)) = self.recording.take() {
            match rec.stop() {
                Ok(path) => {
                    let Some(root) = self.project.root.as_ref() else {
                        self.status =
                            "Projeto sem pasta; não foi possível finalizar a tomada".into();
                        return;
                    };
                    let Some(block) = self.project.blocks.get_mut(self.selected) else {
                        self.status = "Bloco removido antes do fim da gravação".into();
                        return;
                    };
                    let duration_seconds = hound::WavReader::open(&path)
                        .map(|reader| reader.duration() as f32 / reader.spec().sample_rate as f32)
                        .unwrap_or(0.0);
                    let relative = path
                        .strip_prefix(root)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/");
                    block.takes.push(Take {
                        path: relative,
                        duration_seconds,
                        stale: false,
                    });
                    block.selected_take = Some(block.takes.len() - 1);
                    block.text_snapshot = Some(block.text.clone());
                    self.dirty = true;
                    self.status = "Tomada gravada sem processamento adicional".into();
                }
                Err(e) => self.status = format!("Falha ao finalizar gravação: {e:#}"),
            }
        }
    }
    fn stop_playback(&mut self) {
        self.playback = None;
        self.status = "Reprodução parada".into()
    }
    fn toggle_mic_test(&mut self) {
        if let Some((recorder, path)) = self.mic_test.take() {
            match recorder.stop() {
                Ok(_) => {
                    let _ = std::fs::remove_file(path);
                    self.status = "Teste de microfone encerrado".into();
                }
                Err(e) => self.status = format!("Falha ao encerrar teste: {e:#}"),
            }
            return;
        }
        if self.recording.is_some() {
            self.status = "Encerre a gravação antes de testar o microfone".into();
            return;
        }
        let Some((_, device)) = self.devices.get(self.device_index) else {
            self.status = "Nenhum microfone disponível".into();
            return;
        };
        let path =
            std::env::temp_dir().join(format!("narrarust-mic-test-{}.wav", std::process::id()));
        match audio::Recorder::start(device.clone(), &path) {
            Ok(recorder) => {
                self.mic_test = Some((recorder, path));
                self.status = "Teste ativo: fale para ver o nível".into();
            }
            Err(e) => self.status = format!("Falha ao testar microfone: {e:#}"),
        }
    }
    fn play(&mut self) {
        if self.playback.is_some() {
            self.stop_playback();
            return;
        }
        let Some(path) = self
            .current()
            .and_then(|b| self.project.selected_take_path(b))
        else {
            self.status = "Selecione uma tomada para reproduzir".into();
            return;
        };
        match rodio::OutputStream::try_default() {
            Ok((stream, handle)) => match rodio::Sink::try_new(&handle) {
                Ok(sink) => match std::fs::File::open(path)
                    .map(std::io::BufReader::new)
                    .map_err(anyhow::Error::from)
                    .and_then(|f| rodio::Decoder::new(f).map_err(anyhow::Error::from))
                {
                    Ok(src) => {
                        sink.append(src);
                        self.playback = Some((stream, sink));
                        self.status = "Reproduzindo".into()
                    }
                    Err(e) => self.status = format!("Erro ao abrir áudio: {e}"),
                },
                Err(e) => self.status = format!("Erro de saída: {e}"),
            },
            Err(e) => self.status = format!("Sem dispositivo de saída: {e}"),
        }
    }
    fn save(&mut self) {
        let root = self.project.root.clone().or_else(|| {
            rfd::FileDialog::new()
                .set_title(self.settings.text(
                    "Salvar projeto em",
                    "Save project to",
                    "Guardar proyecto en",
                ))
                .pick_folder()
        });
        if let Some(p) = root {
            self.project.root = Some(p.clone());
            match self.project.save(&p) {
                Ok(()) => {
                    self.dirty = false;
                    if let Some(root) = &self.project.root {
                        self.settings.last_project = root.to_string_lossy().into_owned();
                        self.settings.save();
                    }
                    self.status = "Projeto salvo".into()
                }
                Err(e) => self.status = format!("Falha ao salvar: {e:#}"),
            }
        }
    }
    fn import(&mut self) {
        if self.dirty {
            self.status = "Salve o projeto atual antes de importar outro roteiro".into();
            return;
        }
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Roteiro", &["txt", "md"])
            .pick_file()
        {
            match std::fs::read_to_string(&p) {
                Ok(s) => {
                    self.project = Project::from_script(
                        p.file_stem().unwrap_or_default().to_string_lossy(),
                        &s,
                    );
                    self.dirty = true;
                    self.selected = 0;
                    self.status = "Roteiro importado".into()
                }
                Err(e) => self.status = format!("Falha ao ler arquivo: {e}"),
            }
        }
    }
    fn open(&mut self) {
        if self.dirty {
            self.status = "Salve o projeto atual antes de abrir outro".into();
            return;
        }
        if let Some(p) = rfd::FileDialog::new().pick_file() {
            let dir = if p.is_dir() {
                p
            } else {
                p.parent().unwrap_or(&p).to_path_buf()
            };
            match Project::load(&dir) {
                Ok(v) => {
                    self.settings.last_project = dir.to_string_lossy().into_owned();
                    self.settings.save();
                    self.project = v;
                    self.dirty = false;
                    self.selected = 0;
                    self.status = "Projeto aberto".into()
                }
                Err(e) => self.status = format!("Projeto inválido: {e:#}"),
            }
        }
    }
    fn export(&mut self) {
        let Some(out) = rfd::FileDialog::new()
            .set_title(self.settings.text(
                "Pasta de exportação",
                "Export folder",
                "Carpeta de exportación",
            ))
            .pick_folder()
        else {
            return;
        };
        match export::export_individual(&self.project, &out) {
            Ok(mut paths) => {
                let mix = out.join("narracao_completa.wav");
                match export::export_mix(&self.project, &mix, 0.3) {
                    Ok(()) => {
                        paths.push(mix.clone());
                        if self.settings.format != "WAV" {
                            match export::encode_exports(&paths, &out, &self.settings.format) {
                                Ok(_) => {
                                    self.status = format!(
                                        "{} {}",
                                        self.settings.text(
                                            "Exportação concluída",
                                            "Export complete",
                                            "Exportación completada"
                                        ),
                                        self.settings.format
                                    )
                                }
                                Err(e) => self.status = format!("Falha na codificação: {e:#}"),
                            }
                            return;
                        }
                        self.status = format!(
                            "{}: {}",
                            self.settings.text(
                                "Exportação concluída",
                                "Export complete",
                                "Exportación completada"
                            ),
                            paths.len()
                        )
                    }
                    Err(e) => {
                        self.status = format!("Individuais exportados; falha na mixagem: {e}")
                    }
                }
            }
            Err(e) => self.status = format!("Falha na exportação: {e:#}"),
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.brand_logo.is_none() {
            if let Ok(image) =
                image::load_from_memory(include_bytes!("../assets/NarraRustTitle.png"))
            {
                let mut image = image.to_rgba8();
                // The delivered raster has a white matte. Remove that matte while
                // retaining partially covered edge pixels for a clean overlay.
                for pixel in image.pixels_mut() {
                    let alpha = 255u16 - u16::from(pixel[0].min(pixel[1]).min(pixel[2]));
                    if alpha == 0 {
                        *pixel = image::Rgba([0, 0, 0, 0]);
                        continue;
                    }
                    for channel in &mut pixel.0[..3] {
                        let unblended =
                            (u16::from(*channel).saturating_sub(255 - alpha) * 255) / alpha;
                        *channel = unblended.min(255) as u8;
                    }
                    pixel[3] = alpha as u8;
                }
                let size = [image.width() as usize, image.height() as usize];
                self.brand_logo = Some(ctx.load_texture(
                    "narrarust-brand",
                    egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        let mut style = (*ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(12.0, 10.0);
        style.spacing.button_padding = egui::vec2(14.0, 9.0);
        style.spacing.interact_size.y = 36.0;
        ctx.set_style(style);
        let light = self.settings.light_mode();
        let mut visuals = if light {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        visuals.panel_fill = if light {
            egui::Color32::from_rgb(245, 247, 250)
        } else {
            egui::Color32::from_rgb(4, 22, 46)
        };
        visuals.window_fill = if light {
            egui::Color32::WHITE
        } else {
            egui::Color32::from_rgb(10, 31, 57)
        };
        let light_foreground = egui::Color32::from_rgb(4, 22, 46);
        let selected_foreground = egui::Color32::WHITE;
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(245, 87, 3);
        visuals.widgets.active.fg_stroke.color = selected_foreground;
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(196, 68, 0);
        visuals.widgets.hovered.fg_stroke.color = selected_foreground;
        visuals.selection.bg_fill = egui::Color32::from_rgb(245, 87, 3);
        visuals.selection.stroke.color = selected_foreground;
        visuals.widgets.inactive.bg_fill = if light {
            egui::Color32::from_rgb(226, 232, 240)
        } else {
            egui::Color32::from_rgb(18, 42, 68)
        };
        visuals.widgets.inactive.fg_stroke.color = if light {
            light_foreground
        } else {
            egui::Color32::from_rgb(228, 235, 243)
        };
        visuals.extreme_bg_color = if light {
            egui::Color32::from_rgb(232, 237, 243)
        } else {
            egui::Color32::from_rgb(7, 27, 50)
        };
        visuals.widgets.noninteractive.bg_fill = visuals.panel_fill;
        visuals.widgets.noninteractive.fg_stroke.color = if light {
            egui::Color32::from_rgb(31, 49, 68)
        } else {
            egui::Color32::from_rgb(228, 235, 243)
        };
        ctx.set_visuals(visuals);
        if !self.show_settings {
            ctx.input(|i| {
                if i.key_pressed(egui::Key::F9) {
                    self.begin_record()
                }
                if i.key_pressed(egui::Key::F8) {
                    self.play()
                }
                if i.modifiers.ctrl && i.key_pressed(egui::Key::S) {
                    self.save()
                }
                if i.modifiers.alt
                    && i.key_pressed(egui::Key::ArrowRight)
                    && self.recording.is_none()
                {
                    self.selected =
                        (self.selected + 1).min(self.project.blocks.len().saturating_sub(1))
                }
                if i.modifiers.alt
                    && i.key_pressed(egui::Key::ArrowLeft)
                    && self.recording.is_none()
                {
                    self.selected = self.selected.saturating_sub(1)
                }
            });
        }
        if self
            .recording
            .as_ref()
            .is_some_and(|(_, t, _)| t.elapsed() > Duration::from_secs(60))
        {
            ctx.request_repaint_after(Duration::from_millis(100))
        }
        if self.dirty
            && self.project.root.is_some()
            && self.last_autosave.elapsed() >= Duration::from_secs(30)
        {
            if let Some(root) = self.project.root.as_ref() {
                match self.project.save(root) {
                    Ok(()) => {
                        self.dirty = false;
                        self.status = "Salvamento automático concluído".into();
                    }
                    Err(e) => self.status = format!("Falha no salvamento automático: {e:#}"),
                }
            }
            self.last_autosave = Instant::now();
        }
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                if let Some(logo) = &self.brand_logo {
                    ui.add(egui::Image::new((logo.id(), egui::vec2(180.0, 60.0))));
                } else {
                    ui.heading(
                        egui::RichText::new("NarraRust")
                            .size(25.0)
                            .strong()
                            .color(egui::Color32::from_rgb(245, 87, 3)),
                    );
                }
                if self.show_settings {
                    ui.label(
                        self.settings
                            .text("PREFERÊNCIAS", "PREFERENCES", "PREFERENCIAS"),
                    );
                    if ui
                        .button(self.settings.text(
                            "← Voltar ao estúdio",
                            "← Back to studio",
                            "← Volver al estudio",
                        ))
                        .clicked()
                    {
                        self.show_settings = false;
                    }
                } else {
                    ui.separator();
                    ui.label(&self.project.name);
                    if ui
                        .button(self.settings.text("Novo", "New", "Nuevo"))
                        .clicked()
                    {
                        if self.dirty {
                            self.status = "Salve o projeto atual antes de criar outro".into();
                        } else if let Some(dir) = rfd::FileDialog::new()
                            .set_title(self.settings.text(
                                "Pasta do novo projeto",
                                "New project folder",
                                "Carpeta del nuevo proyecto",
                            ))
                            .pick_folder()
                        {
                            let project = Project {
                                name: dir
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| "Novo projeto".into()),
                                root: Some(dir),
                                ..Project::default()
                            };
                            self.project = project;
                            self.settings.last_project = self
                                .project
                                .root
                                .as_ref()
                                .unwrap()
                                .to_string_lossy()
                                .into_owned();
                            self.settings.first_run = false;
                            self.settings.save();
                            self.selected = 0;
                            self.dirty = true;
                        }
                    }
                    if ui
                        .button(self.settings.text("Abrir", "Open", "Abrir"))
                        .clicked()
                    {
                        self.open()
                    }
                    if ui
                        .button(self.settings.text("Salvar", "Save", "Guardar"))
                        .clicked()
                    {
                        self.save()
                    }
                    if ui
                        .button(self.settings.text(
                            "Importar roteiro",
                            "Import script",
                            "Importar guion",
                        ))
                        .clicked()
                    {
                        self.import()
                    }
                    if ui
                        .button(self.settings.text("Exportar", "Export", "Exportar"))
                        .clicked()
                    {
                        self.export()
                    }
                    if ui
                        .button(
                            self.settings
                                .text("⚙ Preferências", "⚙ Settings", "⚙ Ajustes"),
                        )
                        .clicked()
                    {
                        self.show_settings = true;
                    }
                }
            })
        });
        let mut move_block = None;
        if !self.show_settings {
            egui::SidePanel::left("blocks")
                .resizable(true)
                .default_width(320.)
                .show(ctx, |ui| {
                    ui.heading(self.settings.text("Roteiro", "Script", "Guion"));
                    if ui
                        .button(self.settings.text(
                            "+ Adicionar bloco",
                            "+ Add block",
                            "+ Añadir bloque",
                        ))
                        .clicked()
                    {
                        let id = self.project.blocks.iter().map(|b| b.id).max().unwrap_or(0) + 1;
                        self.project.blocks.push(Block {
                            id,
                            text: "Novo bloco".into(),
                            narration: true,
                            takes: vec![],
                            selected_take: None,
                            text_snapshot: None,
                        });
                        self.selected = self.project.blocks.len() - 1;
                        self.dirty = true
                    }
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for i in 0..self.project.blocks.len() {
                            let b = &self.project.blocks[i];
                            let mark = if b.selected_take.is_some() {
                                "●"
                            } else if !b.takes.is_empty() {
                                "◉"
                            } else {
                                "○"
                            };
                            let title = b.text.lines().next().unwrap_or("(vazio)");
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(
                                        self.selected == i,
                                        format!(
                                            "{mark} {:02}  {}",
                                            i + 1,
                                            if title.is_empty() {
                                                self.settings.text("(vazio)", "(empty)", "(vacío)")
                                            } else {
                                                title.chars().take(22).collect::<String>()
                                            }
                                        ),
                                    )
                                    .clicked()
                                    && self.recording.is_none()
                                {
                                    self.selected = i;
                                }
                                if Self::arrow_button(ui, true).clicked() && i > 0 {
                                    move_block = Some((i, i - 1));
                                }
                                if Self::arrow_button(ui, false).clicked()
                                    && i + 1 < self.project.blocks.len()
                                {
                                    move_block = Some((i, i + 1));
                                }
                                if ui.small_button("×").clicked() && self.recording.is_none() {
                                    self.pending_delete_block = Some(i);
                                }
                            });
                        }
                    });
                });
        }
        if let Some((from, to)) = move_block.filter(|_| self.recording.is_none()) {
            self.project.blocks.swap(from, to);
            if self.selected == from {
                self.selected = to;
            } else if self.selected == to {
                self.selected = from;
            }
            self.dirty = true;
        }
        let mut split_requested = false;
        let mut nav = 0i32;
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.show_settings {
                ui.add_space(0.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(36.0);
                    ui.set_max_width(760.0);
                    ui.heading(
                        egui::RichText::new(self.settings.text(
                            "Personalize seu estúdio",
                            "Personalize your studio",
                            "Personaliza tu estudio",
                        ))
                        .size(32.0)
                        .strong()
                        .color(if light {
                            egui::Color32::from_rgb(4, 22, 46)
                        } else {
                            egui::Color32::from_rgb(245, 247, 250)
                        }),
                    );
                    ui.label(
                        egui::RichText::new(self.settings.text(
                            "Aparência, idioma e formato dos arquivos finais",
                            "Appearance, language and export format",
                            "Apariencia, idioma y formato de exportación",
                        ))
                        .size(16.0)
                        .color(egui::Color32::GRAY),
                    );
                    ui.add_space(24.0);
                    egui::Frame::group(ui.style())
                        .inner_margin(egui::Margin::same(24.0))
                        .rounding(egui::Rounding::same(16.0))
                        .show(ui, |ui| {
                            ui.set_width(660.0);
                            ui.vertical_centered(|ui| {
                                ui.heading(self.settings.text(
                                    "Aparência",
                                    "Appearance",
                                    "Apariencia",
                                ));
                                ui.label(self.settings.text("Tema", "Theme", "Tema"));
                                ui.horizontal(|ui| {
                                    ui.add_space(((ui.available_width() - 360.0) * 0.5).max(0.0));
                                    egui::ComboBox::from_id_salt("theme")
                                        .width(360.0)
                                        .selected_text(self.settings.theme_label())
                                        .show_ui(ui, |ui| {
                                            for (key, label) in [
                                                (
                                                    "system",
                                                    self.settings.text(
                                                        "Seguir sistema",
                                                        "System",
                                                        "Sistema",
                                                    ),
                                                ),
                                                (
                                                    "dark",
                                                    self.settings.text("Escuro", "Dark", "Oscuro"),
                                                ),
                                                (
                                                    "light",
                                                    self.settings.text("Claro", "Light", "Claro"),
                                                ),
                                            ] {
                                                if ui
                                                    .selectable_value(
                                                        &mut self.settings.theme,
                                                        key.into(),
                                                        label,
                                                    )
                                                    .changed()
                                                {
                                                    self.settings.save();
                                                }
                                            }
                                        });
                                });
                                ui.label(self.settings.text("Idioma", "Language", "Idioma"));
                                ui.horizontal(|ui| {
                                    ui.add_space(((ui.available_width() - 360.0) * 0.5).max(0.0));
                                    egui::ComboBox::from_id_salt("language")
                                        .width(360.0)
                                        .selected_text(self.settings.language_label())
                                        .show_ui(ui, |ui| {
                                            for (key, label) in [
                                                ("pt", "Português"),
                                                ("en", "English"),
                                                ("es", "Español"),
                                            ] {
                                                if ui
                                                    .selectable_value(
                                                        &mut self.settings.language,
                                                        key.into(),
                                                        label,
                                                    )
                                                    .changed()
                                                {
                                                    self.settings.save();
                                                }
                                            }
                                        });
                                });
                                ui.label(self.settings.text(
                                    "Formato de exportação",
                                    "Export format",
                                    "Formato de exportación",
                                ));
                                ui.horizontal(|ui| {
                                    ui.add_space(((ui.available_width() - 360.0) * 0.5).max(0.0));
                                    egui::ComboBox::from_id_salt("format")
                                        .width(360.0)
                                        .selected_text(self.settings.format.clone())
                                        .show_ui(ui, |ui| {
                                            for format in ["WAV", "MP3", "AAC"] {
                                                if ui
                                                    .selectable_value(
                                                        &mut self.settings.format,
                                                        format.into(),
                                                        format,
                                                    )
                                                    .changed()
                                                {
                                                    self.settings.save();
                                                }
                                            }
                                        });
                                });
                                ui.add_space(18.0);
                                ui.label(
                                    egui::RichText::new(self.settings.text(
                                        "NarraRust 1.0.0 • Desenvolvido por DVDev",
                                        "NarraRust 1.0.0 • Developed by DVDev",
                                        "NarraRust 1.0.0 • Desarrollado por DVDev",
                                    ))
                                    .color(egui::Color32::GRAY),
                                );
                            });
                        });
                });
            } else if self.project.blocks.is_empty() && self.show_welcome {
                ui.vertical_centered(|ui| {
                    ui.add_space(80.0);
                    ui.heading("NarraRust");
                    ui.label(self.settings.text(
                        "Seu estúdio portátil de narração",
                        "Your portable narration studio",
                        "Tu estudio portátil de narración",
                    ));
                    ui.label(self.settings.text(
                        "Importe um roteiro ou crie um projeto para começar.",
                        "Import a script or create a project to begin.",
                        "Importa un guion o crea un proyecto para empezar.",
                    ));
                    if ui
                        .button(self.settings.text(
                            "Importar roteiro",
                            "Import script",
                            "Importar guion",
                        ))
                        .clicked()
                    {
                        self.import();
                        self.settings.first_run = false;
                        self.settings.save();
                    }
                    if ui
                        .button(
                            self.settings
                                .text("Novo projeto", "New project", "Nuevo proyecto"),
                        )
                        .clicked()
                    {
                        self.show_welcome = false;
                        self.settings.first_run = false;
                        self.settings.save();
                    }
                    if ui
                        .button(self.settings.text("Continuar", "Continue", "Continuar"))
                        .clicked()
                    {
                        self.show_welcome = false;
                        self.settings.first_run = false;
                        self.settings.save();
                    }
                });
            } else {
                if let Some(b) = self.project.blocks.get_mut(self.selected) {
                    ui.horizontal(|ui| {
                        ui.heading(format!(
                            "{} {:02}",
                            self.settings.text("Bloco", "Block", "Bloque"),
                            self.selected + 1
                        ));
                        if ui
                            .checkbox(
                                &mut b.narration,
                                self.settings.text("Narrar", "Narrate", "Narrar"),
                            )
                            .changed()
                        {
                            self.dirty = true;
                        }
                    });
                    let old = b.text.clone();
                    ui.add(
                        egui::TextEdit::multiline(&mut b.text)
                            .font(egui::TextStyle::Body)
                            .desired_rows(10)
                            .desired_width(f32::INFINITY),
                    );
                    if b.text != old {
                        Project::mark_stale(b);
                        self.dirty = true
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .button(self.settings.text("◀ Anterior", "◀ Previous", "◀ Anterior"))
                            .clicked()
                        {
                            nav = -1
                        }
                        if ui
                            .button(self.settings.text("Próximo ▶", "Next ▶", "Siguiente ▶"))
                            .clicked()
                        {
                            nav = 1
                        }
                        if ui
                            .button(self.settings.text(
                                "Dividir após linha",
                                "Split after line",
                                "Dividir después de línea",
                            ))
                            .clicked()
                        {
                            split_requested = true
                        }
                    });
                    ui.separator();
                    ui.label(format!(
                        "{}: {}",
                        self.settings.text("Tomadas", "Takes", "Tomas"),
                        b.takes.len()
                    ));
                    for (i, t) in b.takes.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui
                                .radio(
                                    b.selected_take == Some(i),
                                    format!(
                                        "{} {} • {:.1}s{}",
                                        self.settings.text("Tomada", "Take", "Toma"),
                                        i + 1,
                                        t.duration_seconds,
                                        if t.stale {
                                            self.settings.text(
                                                " • desatualizada",
                                                " • outdated",
                                                " • desactualizada",
                                            )
                                        } else {
                                            String::new()
                                        }
                                    ),
                                )
                                .clicked()
                            {
                                b.selected_take = Some(i);
                                self.dirty = true
                            }
                            if ui
                                .small_button(self.settings.text("Excluir", "Delete", "Eliminar"))
                                .clicked()
                            {
                                self.pending_delete_take = Some((self.selected, i));
                            }
                        });
                    }
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.label(self.settings.text(
                            "Importe um roteiro ou adicione um bloco",
                            "Import a script or add a block",
                            "Importa un guion o añade un bloque",
                        ))
                    });
                }
            }
        });
        if self.recording.is_none() && nav != 0 {
            let count = self.project.blocks.len();
            if nav < 0 {
                self.selected = self.selected.saturating_sub(1)
            } else if self.selected + 1 < count {
                self.selected += 1
            }
        }
        if split_requested && self.recording.is_none() {
            let id = self.project.blocks.iter().map(|x| x.id).max().unwrap_or(0) + 1;
            let split = self.project.blocks.get_mut(self.selected).and_then(|b| {
                b.text.find('\n').map(|pos| {
                    let rest = b.text.split_off(pos + 1);
                    (rest, b.narration)
                })
            });
            if let Some((text, narration)) = split {
                self.project.blocks.insert(
                    self.selected + 1,
                    Block {
                        id,
                        text,
                        narration,
                        takes: vec![],
                        selected_take: None,
                        text_snapshot: None,
                    },
                );
                self.dirty = true
            }
        }
        if let Some(index) = self.pending_delete_block {
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new(self.settings.text("Excluir bloco?", "Delete block?", "¿Eliminar bloque?"))
                .collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label(self.settings.text("O bloco será removido do roteiro. Os WAVs existentes serão preservados na pasta do projeto.", "This block will be removed. Existing WAVs will stay in the project folder.", "Se quitará el bloque. Los WAV existentes permanecerán en la carpeta del proyecto."));
                ui.horizontal(|ui| { confirm = ui.button(self.settings.text("Excluir bloco", "Delete block", "Eliminar bloque")).clicked(); cancel = ui.button(self.settings.text("Cancelar", "Cancel", "Cancelar")).clicked(); });
            });
            if confirm {
                if index < self.project.blocks.len() {
                    self.project.blocks.remove(index);
                    self.selected = self
                        .selected
                        .min(self.project.blocks.len().saturating_sub(1));
                    self.dirty = true;
                }
                self.pending_delete_block = None;
            }
            if cancel {
                self.pending_delete_block = None;
            }
        }
        if let Some((block_index, take_index)) = self.pending_delete_take {
            let mut confirm = false;
            let mut cancel = false;
            egui::Window::new(self.settings.text(
                "Excluir tomada?",
                "Delete take?",
                "¿Eliminar toma?",
            ))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(self.settings.text(
                    "Esta tomada WAV será removida permanentemente.",
                    "This WAV take will be permanently deleted.",
                    "Esta toma WAV se eliminará permanentemente.",
                ));
                ui.horizontal(|ui| {
                    confirm = ui
                        .button(self.settings.text(
                            "Excluir tomada",
                            "Delete take",
                            "Eliminar toma",
                        ))
                        .clicked();
                    cancel = ui
                        .button(self.settings.text("Cancelar", "Cancel", "Cancelar"))
                        .clicked();
                });
            });
            if confirm {
                let path = self
                    .project
                    .blocks
                    .get(block_index)
                    .and_then(|b| b.takes.get(take_index))
                    .and_then(|t| {
                        self.project
                            .root
                            .as_ref()
                            .and_then(|root| model::safe_join(root, &t.path).ok())
                    });
                let remove_ok = match path {
                    Some(p) if p.exists() => std::fs::remove_file(p).map_err(|e| e.to_string()),
                    _ => Ok(()),
                };
                match remove_ok {
                    Ok(()) => {
                        if let Some(block) = self.project.blocks.get_mut(block_index) {
                            if take_index < block.takes.len() {
                                block.takes.remove(take_index);
                                block.selected_take = match block.selected_take {
                                    Some(i) if i == take_index => None,
                                    Some(i) if i > take_index => Some(i - 1),
                                    other => other,
                                };
                                self.dirty = true;
                            }
                        }
                    }
                    Err(e) => self.status = format!("Falha ao excluir tomada: {e}"),
                }
                self.pending_delete_take = None;
            }
            if cancel {
                self.pending_delete_take = None;
            }
        }
        if !self.show_settings {
            egui::TopBottomPanel::bottom("transport").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let recording = self.recording.is_some();
                    if ui
                        .button(if recording {
                            self.settings
                                .text("■ Parar • F9", "■ Stop • F9", "■ Detener • F9")
                        } else {
                            self.settings
                                .text("● Gravar • F9", "● Record • F9", "● Grabar • F9")
                        })
                        .clicked()
                    {
                        self.begin_record()
                    }
                    if ui
                        .button(self.settings.text(
                            "▶ Reproduzir • F8",
                            "▶ Play • F8",
                            "▶ Reproducir • F8",
                        ))
                        .clicked()
                    {
                        self.play()
                    }
                    if ui
                        .button(self.settings.text(
                            "■ Parar reprodução",
                            "■ Stop playback",
                            "■ Detener reproducción",
                        ))
                        .clicked()
                    {
                        self.stop_playback()
                    }
                    ui.separator();
                    if recording {
                        let elapsed = self
                            .recording
                            .as_ref()
                            .map(|(_, t, _)| t.elapsed().as_secs())
                            .unwrap_or(0);
                        ui.colored_label(
                            egui::Color32::RED,
                            format!("REC {:02}:{:02}", elapsed / 60, elapsed % 60),
                        );
                    }
                    ui.label(self.settings.text("Entrada:", "Input:", "Entrada:"));
                    egui::ComboBox::from_id_salt("mic")
                        .selected_text(
                            self.devices
                                .get(self.device_index)
                                .map(|x| x.0.clone())
                                .unwrap_or_else(|| {
                                    self.settings.text(
                                        "sem microfone",
                                        "no microphone",
                                        "sin micrófono",
                                    )
                                }),
                        )
                        .show_ui(ui, |ui| {
                            for (i, (name, _)) in self.devices.iter().enumerate() {
                                ui.selectable_value(&mut self.device_index, i, name);
                            }
                        });
                    if ui.button("↻").clicked() {
                        self.devices = audio::Recorder::devices().unwrap_or_default();
                        self.device_index = 0
                    }
                    if ui
                        .button(if self.mic_test.is_some() {
                            self.settings
                                .text("Parar teste", "Stop test", "Detener prueba")
                        } else {
                            self.settings.text("Testar mic", "Test mic", "Probar mic")
                        })
                        .clicked()
                    {
                        self.toggle_mic_test();
                    }
                    let raw_level = self
                        .recording
                        .as_ref()
                        .map(|(r, _, _)| r.level())
                        .or_else(|| self.mic_test.as_ref().map(|(r, _)| r.level()))
                        .unwrap_or(0.0);
                    let db = 20.0 * raw_level.max(0.00001).log10();
                    let level = ((db + 50.0) / 40.0).clamp(0.0, 1.0);
                    ui.add(
                        egui::ProgressBar::new(level)
                            .desired_width(150.0)
                            .fill(egui::Color32::from_rgb(245, 87, 3)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            crate::strings::lookup(&self.settings.language, &self.status)
                                .unwrap_or_else(|| self.status.clone()),
                        );
                        if self.dirty {
                            ui.colored_label(
                                egui::Color32::YELLOW,
                                self.settings
                                    .text("● Não salvo", "● Unsaved", "● Sin guardar"),
                            );
                        }
                    })
                });
            });
        }
        egui::TopBottomPanel::bottom("footer").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.small("NarraRust 1.0.0");
                ui.separator();
                ui.small(self.settings.text(
                    "Desenvolvido por DVDev",
                    "Developed by DVDev",
                    "Desarrollado por DVDev",
                ));
            });
        });
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.mic_test.is_some() {
                self.toggle_mic_test();
            }
            if self.recording.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.status = "Pare a gravação antes de fechar".into();
            } else if self.dirty {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.confirm_close = true;
            }
        }
        if self.confirm_close {
            egui::Window::new(self.settings.text(
                "Alterações não salvas",
                "Unsaved changes",
                "Cambios sin guardar",
            ))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(self.settings.text(
                    "Salvar as alterações antes de fechar o projeto?",
                    "Save changes before closing the project?",
                    "¿Guardar los cambios antes de cerrar el proyecto?",
                ));
                ui.horizontal(|ui| {
                    if ui
                        .button(self.settings.text(
                            "Salvar e fechar",
                            "Save and close",
                            "Guardar y cerrar",
                        ))
                        .clicked()
                    {
                        self.save();
                        if !self.dirty {
                            self.confirm_close = false;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                    if ui
                        .button(self.settings.text(
                            "Descartar e fechar",
                            "Discard and close",
                            "Descartar y cerrar",
                        ))
                        .clicked()
                    {
                        self.dirty = false;
                        self.confirm_close = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui
                        .button(self.settings.text("Cancelar", "Cancel", "Cancelar"))
                        .clicked()
                    {
                        self.confirm_close = false;
                    }
                });
            });
        }
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}
fn main() -> Result<()> {
    let language = settings::Settings::load();
    let window_title = language.text(
        "NarraRust — Estúdio de narração",
        "NarraRust — Narration Studio",
        "NarraRust — Estudio de narración",
    );
    let icon = image::load_from_memory(include_bytes!("../assets/NarraRustIcon.ico"))
        .ok()
        .map(|i| {
            let rgba = i.to_rgba8();
            egui::IconData {
                rgba: rgba.into_raw(),
                width: i.width(),
                height: i.height(),
            }
        });
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1440., 900.])
        .with_min_inner_size([960., 640.]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let opts = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(&window_title, opts, Box::new(|_| Ok(Box::<App>::default())))
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    Ok(())
}
