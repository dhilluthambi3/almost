use egui::{
    Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Id,
    Layout, Margin, RichText, Sense, Stroke, Ui, Vec2,
};
use std::fs;

use crate::anatomy::{
    DensityPreset, FigureSex, FormKind, PairMode, RenderMode, SkinFinish, SkinTone,
};
use crate::contact::TouchGesture;
use crate::theme::{rgb_to_egui, AppPalette, PaletteMode};

pub const EDITORIAL_FONT: &str = "editorial";

pub fn install_typography(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Clean modern UI sans-serif
    if let Ok(bytes) = fs::read("/usr/share/fonts/noto/NotoSans-Regular.ttf") {
        fonts
            .font_data
            .insert("noto_sans".into(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "noto_sans".into());
    }

    // Editorial italic display serif for "almost" and poetic captions
    let serif_bytes = fs::read("/usr/share/fonts/noto/NotoSerifDisplay-Italic.ttf")
        .or_else(|_| fs::read("/usr/share/fonts/noto/NotoSerif-Italic.ttf"))
        .or_else(|_| fs::read("/usr/share/fonts/noto/NotoSerif-Regular.ttf"));
    if let Ok(bytes) = serif_bytes {
        fonts
            .font_data
            .insert("noto_serif".into(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Name(EDITORIAL_FONT.into()))
            .or_default()
            .push("noto_serif".into());
    } else {
        fonts
            .families
            .entry(FontFamily::Name(EDITORIAL_FONT.into()))
            .or_default()
            .push("noto_sans".into());
    }

    // Refined monospace for quiet telemetry indices
    if let Ok(bytes) = fs::read("/usr/share/fonts/TTF/CaskaydiaMonoNerdFont-Regular.ttf") {
        fonts
            .font_data
            .insert("caskaydia".into(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "caskaydia".into());
    }

    ctx.set_fonts(fonts);
}

pub fn apply_luxury_theme(ctx: &egui::Context, palette: &AppPalette) {
    let mut style = (*ctx.style()).clone();
    let accent = rgb_to_egui(palette.accent);
    let text = rgb_to_egui(palette.text);
    let muted = rgb_to_egui(palette.muted);

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::from_rgba_unmultiplied(16, 13, 22, 222);
    visuals.window_fill = Color32::from_rgba_unmultiplied(16, 13, 22, 232);
    visuals.window_corner_radius = CornerRadius::same(18);
    visuals.window_stroke =
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 240, 228, 22));
    visuals.override_text_color = Some(text);
    visuals.selection.bg_fill =
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 65);
    visuals.selection.stroke = Stroke::new(1.0_f32, accent);

    // Sleek minimal sliders & subtle rounded widgets
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(10);
    visuals.widgets.noninteractive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 8);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, muted);

    visuals.widgets.inactive.corner_radius = CornerRadius::same(10);
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    visuals.widgets.inactive.weak_bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 12);
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;

    visuals.widgets.hovered.corner_radius = CornerRadius::same(10);
    visuals.widgets.hovered.bg_fill =
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 44);
    visuals.widgets.hovered.weak_bg_fill =
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 34);
    visuals.widgets.hovered.bg_stroke = Stroke::new(
        1.0_f32,
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 120),
    );

    visuals.widgets.active.corner_radius = CornerRadius::same(10);
    visuals.widgets.active.bg_fill = accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent);

    style.visuals = visuals;
    style.spacing.slider_width = 148.0;
    style.spacing.slider_rail_height = 4.0;
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    ctx.set_style(style);
}

pub struct UiSnapshot {
    pub paused: bool,
    pub pause_reason: String,
    pub show_opening: bool,
    pub show_studio: bool,
    pub hide_hud: bool,
    pub render_mode: RenderMode,
    pub sex_morph: f32,
    pub sculpt_tone: f32,
    pub skin_tone: SkinTone,
    pub skin_finish: SkinFinish,
    pub skin_texture_detail: f32,
    pub pair_mode: PairMode,
    pub form: FormKind,
    pub density: DensityPreset,
    pub gesture: TouchGesture,
    pub palette_mode: PaletteMode,
    pub light_angle: f32,
    pub shadow_softness: f32,
    pub candle_flicker: bool,
    pub thermal_memory: bool,
    pub reach: f32,
    pub weight: f32,
    pub reduced_motion: bool,
    pub master_vol: f32,
    pub friction_vol: f32,
    pub room_vol: f32,
    pub phase_label: &'static str,
    pub heart_bpm: f32,
    pub warmth: f32,
    pub slip: f32,
    pub fps: f32,
}

#[derive(Default)]
pub struct UiActions {
    pub resume: bool,
    pub quit: bool,
    pub dismiss_opening: bool,
    pub set_render_mode: Option<RenderMode>,
    pub set_sex_morph: Option<f32>,
    pub set_sculpt_tone: Option<f32>,
    pub set_skin_tone: Option<SkinTone>,
    pub set_skin_finish: Option<SkinFinish>,
    pub set_skin_texture_detail: Option<f32>,
    pub set_pair_mode: Option<PairMode>,
    pub set_form: Option<FormKind>,
    pub set_density: Option<DensityPreset>,
    pub set_gesture: Option<TouchGesture>,
    pub set_palette_mode: Option<PaletteMode>,
    pub set_light_angle: Option<f32>,
    pub set_shadow_softness: Option<f32>,
    pub set_candle_flicker: Option<bool>,
    pub set_thermal_memory: Option<bool>,
    pub clear_thermal: bool,
    pub set_reach: Option<f32>,
    pub set_weight: Option<f32>,
    pub set_reduced_motion: Option<bool>,
    pub set_volumes: Option<(f32, f32, f32)>,
    pub toggle_studio: bool,
    pub toggle_hud: bool,
    pub reset_camera: bool,
}

fn editorial_text(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Name(EDITORIAL_FONT.into())))
        .color(color)
}

fn glass_frame(corner: u8, pad_x: i8, pad_y: i8) -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(15, 12, 21, 214))
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(255, 240, 228, 22),
        ))
        .corner_radius(CornerRadius::same(corner))
        .inner_margin(Margin::symmetric(pad_x, pad_y))
}

/// Custom pill button with warm glow when selected and whisper-quiet typography.
fn pill_tab(
    ui: &mut Ui,
    label: &str,
    active: bool,
    accent: Color32,
    text: Color32,
    muted: Color32,
) -> bool {
    let font = FontId::proportional(12.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, text);
    let desired = Vec2::new(galley.size().x + 18.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let bg = if active {
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 44)
        } else if hovered {
            Color32::from_rgba_unmultiplied(255, 245, 238, 16)
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if active {
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 140),
            )
        } else {
            Stroke::NONE
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(14),
            bg,
            stroke,
            egui::StrokeKind::Inside,
        );

        let fg = if active {
            text
        } else if hovered {
            Color32::from_rgba_unmultiplied(text.r(), text.g(), text.b(), 230)
        } else {
            muted
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            fg,
        );
    }
    resp.clicked()
}

/// Minimal underline tab for the center form switcher (editorial gallery style).
fn form_tab(
    ui: &mut Ui,
    label: &str,
    active: bool,
    accent: Color32,
    text: Color32,
    muted: Color32,
) -> bool {
    let font = FontId::proportional(12.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, text);
    let desired = Vec2::new(galley.size().x + 14.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let fg = if active {
            text
        } else if hovered {
            Color32::from_rgba_unmultiplied(text.r(), text.g(), text.b(), 220)
        } else {
            muted
        };
        ui.painter().text(
            rect.center() - Vec2::new(0.0, 1.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            fg,
        );
        if active {
            let line_y = rect.bottom() - 2.0;
            ui.painter().line_segment(
                [
                    egui::pos2(rect.left() + 8.0, line_y),
                    egui::pos2(rect.right() - 8.0, line_y),
                ],
                Stroke::new(1.8_f32, accent),
            );
        }
    }
    resp.clicked()
}

fn subtle_divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 16.0), Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.center().x, rect.top()),
            egui::pos2(rect.center().x, rect.bottom()),
        ],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 240, 228, 24)),
    );
}

pub fn draw_gallery_ui(ctx: &egui::Context, snap: &UiSnapshot, palette: &AppPalette) -> UiActions {
    let mut act = UiActions::default();
    let accent = rgb_to_egui(palette.accent);
    let text = rgb_to_egui(palette.text);
    let muted = rgb_to_egui(palette.muted);
    let bg_solid = rgb_to_egui(palette.bg);

    // 1. Opaque Privacy Pause Veil (Page 10: hides last frame cleanly on Esc or focus loss)
    if snap.paused {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(bg_solid))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.30);
                    ui.label(
                        RichText::new(format!(
                            "ALMOST  ·  v{}  ·  PAUSED",
                            env!("CARGO_PKG_VERSION")
                        ))
                        .size(10.5)
                        .color(accent)
                        .family(FontFamily::Monospace),
                    );
                    ui.add_space(10.0);
                    ui.label(editorial_text("Take a breath", 36.0, text));
                    ui.add_space(8.0);
                    ui.label(RichText::new(&snap.pause_reason).size(13.0).color(muted));
                    ui.add_space(28.0);

                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 252.0).max(0.0) * 0.5);
                        let resume_btn =
                            egui::Button::new(RichText::new("Resume").size(13.0).color(bg_solid))
                                .fill(accent)
                                .corner_radius(CornerRadius::same(18));
                        if ui.add_sized([120.0, 36.0], resume_btn).clicked() {
                            act.resume = true;
                        }
                        ui.add_space(10.0);
                        let quit_btn =
                            egui::Button::new(RichText::new("Quit").size(13.0).color(text))
                                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 14))
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgba_unmultiplied(255, 240, 228, 28),
                                ))
                                .corner_radius(CornerRadius::same(18));
                        if ui.add_sized([120.0, 36.0], quit_btn).clicked() {
                            act.quit = true;
                        }
                    });
                });
            });
        return act;
    }

    // 2. Minimal Top-Left Wordmark (quiet, editorial, never intrusive)
    if !snap.hide_hud {
        egui::Area::new(Id::new("top_wordmark"))
            .anchor(Align2::LEFT_TOP, [24.0, 18.0])
            .interactable(false)
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(editorial_text(
                        "almost",
                        24.0,
                        Color32::from_rgba_unmultiplied(text.r(), text.g(), text.b(), 225),
                    ));
                    let fig_tag = if snap.form == FormKind::AlmostTwo {
                        snap.pair_mode.label()
                    } else if snap.sex_morph < 0.35 {
                        "FEMALE"
                    } else if snap.sex_morph > 0.65 {
                        "MALE"
                    } else {
                        "BLEND"
                    };
                    let sub = format!(
                        "{}  ·  {}  ·  {}",
                        fig_tag,
                        snap.render_mode.label().to_uppercase(),
                        snap.form.short_label().to_uppercase()
                    );
                    ui.label(
                        RichText::new(sub)
                            .size(9.5)
                            .color(Color32::from_rgba_unmultiplied(
                                muted.r(),
                                muted.g(),
                                muted.b(),
                                185,
                            ))
                            .family(FontFamily::Monospace),
                    );
                });
            });
    }

    // 3. Minimal Top-Right Floating Pill: [Skin | Veil | Particles] + Studio + Pure Hide
    if !snap.hide_hud && !snap.show_opening {
        egui::Area::new(Id::new("top_right_controls"))
            .anchor(Align2::RIGHT_TOP, [-20.0, 18.0])
            .show(ctx, |ui| {
                glass_frame(18, 6, 4).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        for mode in [RenderMode::Skin, RenderMode::Veil, RenderMode::Particles] {
                            if pill_tab(
                                ui,
                                mode.label(),
                                snap.render_mode == mode,
                                accent,
                                text,
                                muted,
                            ) {
                                act.set_render_mode = Some(mode);
                            }
                        }
                        subtle_divider(ui);
                        if pill_tab(ui, "Studio", snap.show_studio, accent, text, muted) {
                            act.toggle_studio = true;
                        }
                        if pill_tab(ui, "Hide", false, accent, text, muted) {
                            act.toggle_hud = true;
                        }
                    });
                });
            });
    }

    // 4. Subtle Opening Veil (slips away on Enter, Begin, or first reach)
    if snap.show_opening && !snap.hide_hud {
        egui::Area::new(Id::new("opening_card"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -34.0])
            .show(ctx, |ui| {
                glass_frame(20, 26, 18).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.label(
                                RichText::new("01  /  A STUDY OF TOUCH")
                                    .size(10.0)
                                    .color(accent)
                                    .family(FontFamily::Monospace),
                            );
                            ui.label(editorial_text("What happens when you stop moving your hand?", 21.0, text));
                            ui.label(
                                RichText::new("Drag to caress  ·  Hold still for warmth  ·  Right-drag to orbit  ·  Alt-drag to sweep light")
                                    .size(11.5)
                                    .color(muted),
                            );
                        });
                        ui.add_space(28.0);
                        let begin_btn = egui::Button::new(RichText::new("Begin").size(13.0).color(bg_solid))
                            .fill(accent)
                            .corner_radius(CornerRadius::same(18));
                        if ui.add_sized([92.0, 36.0], begin_btn).clicked() {
                            act.dismiss_opening = true;
                        }
                    });
                });
            });
        return act;
    }

    // 5. Sleek Single-Row Floating Bottom Glass Dock (Luxury editorial capsule)
    if !snap.hide_hud {
        let dock_x_offset = if snap.show_studio { -152.0 } else { 0.0 };
        egui::Area::new(Id::new("bottom_dock"))
            .anchor(Align2::CENTER_BOTTOM, [dock_x_offset, -18.0])
            .show(ctx, |ui| {
                glass_frame(22, 10, 5).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;

                        // Female / Male toggle (or F+M / F+F / M+M in Almost)
                        if snap.form == FormKind::AlmostTwo {
                            for pm in [
                                PairMode::FemaleMale,
                                PairMode::FemaleFemale,
                                PairMode::MaleMale,
                            ] {
                                if pill_tab(
                                    ui,
                                    pm.label(),
                                    snap.pair_mode == pm,
                                    accent,
                                    text,
                                    muted,
                                ) {
                                    act.set_pair_mode = Some(pm);
                                }
                            }
                        } else {
                            let is_fem = snap.sex_morph < 0.5;
                            if pill_tab(ui, FigureSex::Female.label(), is_fem, accent, text, muted)
                            {
                                act.set_sex_morph = Some(0.0);
                            }
                            if pill_tab(ui, FigureSex::Male.label(), !is_fem, accent, text, muted) {
                                act.set_sex_morph = Some(1.0);
                            }
                        }

                        subtle_divider(ui);

                        // 9 Sculpted Anatomical Focus Views
                        for f in FormKind::ALL {
                            if form_tab(ui, f.short_label(), snap.form == f, accent, text, muted) {
                                act.set_form = Some(f);
                            }
                        }

                        subtle_divider(ui);

                        // Expressive Touch Gestures
                        for g in [
                            TouchGesture::Caress,
                            TouchGesture::Part,
                            TouchGesture::DrawIn,
                            TouchGesture::Ripple,
                            TouchGesture::Turn,
                        ] {
                            if pill_tab(ui, g.label(), snap.gesture == g, accent, text, muted) {
                                act.set_gesture = Some(g);
                            }
                        }
                    });
                });
            });
    }

    // 6. Floating Glass Studio Drawer (Tab) — airy floating card, never an ugly grey IDE sidebar!
    if snap.show_studio && !snap.hide_hud {
        egui::Area::new(Id::new("studio_drawer"))
            .anchor(Align2::RIGHT_TOP, [-20.0, 62.0])
            .show(ctx, |ui| {
                glass_frame(20, 18, 16).show(ui, |ui| {
                    ui.set_width(276.0);
                    ui.set_max_height((ctx.screen_rect().height() - 96.0).max(260.0));

                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;

                        // Header
                        ui.horizontal(|ui| {
                            ui.label(editorial_text("Studio", 19.0, text));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pill_tab(ui, "✕", false, accent, text, muted) {
                                    act.toggle_studio = true;
                                }
                                ui.label(
                                    RichText::new(format!("{:.0} fps", snap.fps))
                                        .size(10.0)
                                        .color(muted)
                                        .family(FontFamily::Monospace),
                                );
                            });
                        });

                        // --- Anatomy & Skin ---
                        section_heading(ui, "ANATOMY & SKIN", accent);

                        let mut morph = snap.sex_morph;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Form").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(egui::Slider::new(&mut morph, 0.0..=1.0).show_value(false))
                                    .changed()
                                {
                                    act.set_sex_morph = Some(morph);
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Female").size(10.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new("Male").size(10.0).color(muted));
                            });
                        });

                        let mut sculpt = snap.sculpt_tone;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Sculpt").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(&mut sculpt, 0.0..=1.0).show_value(false),
                                    )
                                    .changed()
                                {
                                    act.set_sculpt_tone = Some(sculpt);
                                }
                            });
                        });

                        let mut detail = snap.skin_texture_detail;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Skin pores").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(&mut detail, 0.0..=1.0).show_value(false),
                                    )
                                    .changed()
                                {
                                    act.set_skin_texture_detail = Some(detail);
                                }
                            });
                        });

                        // Circular Skin Tone Swatches
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Tone").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                for tone in SkinTone::ALL.into_iter().rev() {
                                    let (_, _, rgb) = tone.colors();
                                    let swatch = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                    let selected = snap.skin_tone == tone;
                                    let (rect, resp) =
                                        ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                    ui.painter().circle_filled(rect.center(), 8.5, swatch);
                                    if selected {
                                        ui.painter().circle_stroke(
                                            rect.center(),
                                            10.5,
                                            Stroke::new(1.6_f32, accent),
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().circle_stroke(
                                            rect.center(),
                                            10.0,
                                            Stroke::new(1.0_f32, text),
                                        );
                                    }
                                    if resp.on_hover_text(tone.label()).clicked() {
                                        act.set_skin_tone = Some(tone);
                                    }
                                }
                            });
                        });

                        // Tactile Skin Finish (Matte / Natural / Dewy Oil)
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Finish").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                for fin in SkinFinish::ALL.into_iter().rev() {
                                    if pill_tab(
                                        ui,
                                        fin.label(),
                                        snap.skin_finish == fin,
                                        accent,
                                        text,
                                        muted,
                                    ) {
                                        act.set_skin_finish = Some(fin);
                                    }
                                }
                            });
                        });

                        // --- Light, Shadow & Atmosphere ---
                        section_heading(ui, "LIGHT, SHADOW & ATMOSPHERE", accent);

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                            for pm in PaletteMode::ALL {
                                if pill_tab(
                                    ui,
                                    pm.label(),
                                    snap.palette_mode == pm,
                                    accent,
                                    text,
                                    muted,
                                ) {
                                    act.set_palette_mode = Some(pm);
                                }
                            }
                        });

                        let mut la = snap.light_angle;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Key light").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut la,
                                            -std::f32::consts::PI..=std::f32::consts::PI,
                                        )
                                        .show_value(false),
                                    )
                                    .changed()
                                {
                                    act.set_light_angle = Some(la);
                                }
                            });
                        });

                        let mut ss = snap.shadow_softness;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Shadows").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(egui::Slider::new(&mut ss, 0.1..=1.0).show_value(false))
                                    .changed()
                                {
                                    act.set_shadow_softness = Some(ss);
                                }
                            });
                        });

                        ui.horizontal(|ui| {
                            let mut cf = snap.candle_flicker;
                            if ui
                                .checkbox(
                                    &mut cf,
                                    RichText::new("Candle flicker").size(11.5).color(muted),
                                )
                                .changed()
                            {
                                act.set_candle_flicker = Some(cf);
                            }
                            let mut tm = snap.thermal_memory;
                            if ui
                                .checkbox(
                                    &mut tm,
                                    RichText::new("Heat trails").size(11.5).color(muted),
                                )
                                .changed()
                            {
                                act.set_thermal_memory = Some(tm);
                            }
                        });

                        ui.horizontal(|ui| {
                            if pill_tab(ui, "Cool Heat (C)", false, accent, text, muted) {
                                act.clear_thermal = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new("Alt+Drag sweeps light")
                                        .size(10.0)
                                        .color(muted),
                                );
                            });
                        });

                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Particles").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                for d in [
                                    DensityPreset::Marble,
                                    DensityPreset::Velvet,
                                    DensityPreset::Whisper,
                                ] {
                                    if pill_tab(
                                        ui,
                                        d.label(),
                                        snap.density == d,
                                        accent,
                                        text,
                                        muted,
                                    ) {
                                        act.set_density = Some(d);
                                    }
                                }
                            });
                        });

                        // --- Touch & Sensation ---
                        section_heading(ui, "TOUCH & PRESENCE", accent);

                        let mut reach = snap.reach;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Reach").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(&mut reach, 0.14..=0.75)
                                            .show_value(false),
                                    )
                                    .changed()
                                {
                                    act.set_reach = Some(reach);
                                }
                            });
                        });

                        let mut weight = snap.weight;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Weight").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(&mut weight, 0.16..=1.0)
                                            .show_value(false),
                                    )
                                    .changed()
                                {
                                    act.set_weight = Some(weight);
                                }
                            });
                        });

                        // Quiet live warmth & pulse indicator
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{}  ·  {:.0} bpm",
                                    snap.phase_label, snap.heart_bpm
                                ))
                                .size(10.5)
                                .color(accent)
                                .family(FontFamily::Monospace),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("slip {:.2}", snap.slip))
                                        .size(10.5)
                                        .color(muted)
                                        .family(FontFamily::Monospace),
                                );
                            });
                        });
                        draw_thin_meter(ui, snap.warmth, accent);

                        // --- Sound ---
                        section_heading(ui, "SOUND", accent);
                        let (mut mv, mut fv, mut rv) =
                            (snap.master_vol, snap.friction_vol, snap.room_vol);
                        let mut vol_dirty = false;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Master").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                vol_dirty |= ui
                                    .add(egui::Slider::new(&mut mv, 0.0..=1.0).show_value(false))
                                    .changed();
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Friction").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                vol_dirty |= ui
                                    .add(egui::Slider::new(&mut fv, 0.0..=1.0).show_value(false))
                                    .changed();
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Room & Breath").size(12.0).color(muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                vol_dirty |= ui
                                    .add(egui::Slider::new(&mut rv, 0.0..=1.0).show_value(false))
                                    .changed();
                            });
                        });
                        if vol_dirty {
                            act.set_volumes = Some((mv, fv, rv));
                        }

                        ui.add_space(2.0);
                        let mut rm = snap.reduced_motion;
                        if ui
                            .checkbox(
                                &mut rm,
                                RichText::new("Reduced motion").size(12.0).color(muted),
                            )
                            .changed()
                        {
                            act.set_reduced_motion = Some(rm);
                        }

                        ui.horizontal(|ui| {
                            if pill_tab(ui, "Reset View (R)", false, accent, text, muted) {
                                act.reset_camera = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "v{} ({})",
                                        env!("CARGO_PKG_VERSION"),
                                        env!("ALMOST_GIT_HASH")
                                    ))
                                    .size(9.5)
                                    .color(muted)
                                    .family(FontFamily::Monospace),
                                );
                            });
                        });
                    });
                });
            });
    }

    act
}

fn section_heading(ui: &mut Ui, title: &str, accent: Color32) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 240, 228, 18)),
    );
    ui.label(
        RichText::new(title)
            .size(9.5)
            .color(Color32::from_rgba_unmultiplied(
                accent.r(),
                accent.g(),
                accent.b(),
                200,
            ))
            .family(FontFamily::Monospace),
    );
}

fn draw_thin_meter(ui: &mut Ui, value: f32, accent: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(255, 240, 228, 18),
    );
    let fill_w = (rect.width() * value.clamp(0.0, 1.0)).max(0.0);
    if fill_w > 0.5 {
        let fill_rect = egui::Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
        ui.painter()
            .rect_filled(fill_rect, CornerRadius::same(2), accent);
    }
}
