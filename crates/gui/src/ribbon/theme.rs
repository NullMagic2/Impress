//! Application colours only. Document styles and paper are independent.
use super::{Action, Ribbon, colour_menu, face, mix, styles};
use serde::{Deserialize, Serialize};
use std::{cell::Cell, rc::Rc};
use wxdragon::{
    Colour,
    geometry::Point,
    syssettings::{SystemColour, SystemSettings},
    window::WxWidget,
};

type Rgb = [u8; 3];
const ACCENTS: [Rgb; 8] = [
    [46, 106, 212],
    [133, 78, 214],
    [192, 54, 144],
    [208, 58, 68],
    [216, 93, 24],
    [201, 145, 8],
    [37, 146, 79],
    [0, 140, 148],
];

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Classic,
    Dark,
    System,
}

// Keep reading existing numeric presets. Store custom accents by value so
// deleting or reordering a saved swatch cannot change the active theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Accent {
    Preset(u8),
    Custom(Rgb),
}

impl Default for Accent {
    fn default() -> Self {
        Self::Preset(0)
    }
}

fn parse_rgb(hex: &str) -> Result<Rgb, String> {
    let c = styles::hex_colour(hex).ok_or_else(|| crate::i18n::text("Invalid color"))?;
    Ok([c.r, c.g, c.b])
}

impl Accent {
    fn from_picker(value: Option<&str>) -> Result<Self, String> {
        let Some(hex) = value else {
            return Ok(Self::default());
        };
        let rgb = parse_rgb(hex)?;
        Ok(match ACCENTS.iter().position(|&v| v == rgb) {
            Some(index) => Self::Preset(index as u8 + 1),
            None => Self::Custom(rgb),
        })
    }
}

#[derive(Default, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    mode: Mode,
    accent: Accent,
    interface: Option<Rgb>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub mode: Mode,
    pub(super) choice: Accent,
    pub surface: Rgb,
    pub chrome: Rgb,
    pub chrome_ink: Rgb,
    pub interface: Option<Rgb>,
    automatic_chrome: Rgb,
    pub ink: Rgb,
    pub edge: Rgb,
    pub band: Rgb,
    pub accent: Rgb,
    automatic: Rgb,
    system: (Rgb, Rgb, Rgb),
}
thread_local! {
    static SETTINGS: Cell<Settings> = Cell::new(Settings::default());
    static CURRENT: Cell<Option<Palette>> = const {Cell::new(None)};
}
pub(super) fn load() {
    let settings = crate::data_dir::user_data_dir()
        .and_then(|path| std::fs::read(path.join("theme.json")).ok())
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    SETTINGS.set(settings);
}
impl Settings {
    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        if mode == Mode::System {
            // Selecting System explicitly returns control to the desktop.
            // Custom swatches are stored separately and remain available.
            self.accent = Accent::default();
            self.interface = None;
        }
    }
}

pub(super) fn select(action: Action) -> Result<(), String> {
    let mut s = SETTINGS.get();
    match action {
        Action::Theme(mode) => s.set_mode(mode),
        Action::AutomaticInterface => s.interface = None,
        Action::AutomaticAccent => s.accent = Accent::default(),
        _ => return Ok(()),
    }
    save(s)
}

pub(super) fn show_picker(ribbon: &Ribbon, action: Action) {
    let p = palette();
    let (button, current, automatic) = match action {
        Action::CustomInterface => (
            ribbon.ui.interface_custom_button,
            p.interface,
            p.automatic_chrome,
        ),
        Action::CustomAccent => (
            ribbon.ui.accent_custom_button,
            (p.choice != Accent::default()).then_some(p.accent),
            p.automatic,
        ),
        _ => return,
    };
    let anchor = crate::gtk_native::to_screen(&button, Point::new(0, button.get_size().height));
    let owner = ribbon.owner.clone();
    let selected = current.map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"));
    colour_menu::popup(
        &ribbon.ui.main_frame,
        anchor,
        selected.as_deref(),
        colour_menu::Palette::Theme(automatic),
        move |value| {
            let Some(ribbon) = owner.upgrade() else {
                return Ok(());
            };
            let mut settings = SETTINGS.get();
            if action == Action::CustomInterface {
                settings.interface = value.as_deref().map(parse_rgb).transpose()?;
            } else {
                settings.accent = Accent::from_picker(value.as_deref())?;
            }
            save(settings)?;
            ribbon.follow_theme();
            ribbon.last_key.borrow_mut().take();
            Ok(())
        },
    );
}

fn save(s: Settings) -> Result<(), String> {
    let root = crate::data_dir::user_data_dir().ok_or("The user data folder is unavailable.")?;
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    format::atomic_write(&root.join("theme.json"), |file| {
        serde_json::to_writer(file, &s).map_err(|e| e.to_string())
    })?;
    SETTINGS.set(s);
    Ok(())
}
pub fn wx([r, g, b]: Rgb) -> Colour {
    Colour::rgb(r, g, b)
}
fn system_color(id: SystemColour) -> Rgb {
    let c = SystemSettings::get_colour(id);
    [c.r, c.g, c.b]
}
// Pick the higher-contrast text color using linear sRGB luminance.
pub(super) fn contrast_ink(rgb: Rgb) -> Rgb {
    let [r, g, b] = rgb.map(|v| {
        let v = v as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    if 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.179 {
        [0; 3]
    } else {
        [255; 3]
    }
}
pub(super) fn dark([r, g, b]: Rgb) -> bool {
    299 * r as u32 + 587 * g as u32 + 114 * (b as u32) < 128000
}

#[cfg(windows)]
fn windows_colors(native: (Rgb, Rgb, Rgb), highlight: Rgb) -> (Rgb, Rgb, Rgb, Rgb) {
    use windows_sys::Win32::{
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW},
        },
    };
    fn preference(key: &str, name: &str) -> Option<u32> {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
        let mut value = 0u32;
        let mut bytes = size_of::<u32>() as u32;
        let result = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&raw mut value).cast(),
                &mut bytes,
            )
        };
        (result == 0).then_some(value)
    }
    let (mut bg, mut chrome, mut fg) = native;
    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    if unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, (&raw mut hc).cast(), 0) }
        != 0
        && hc.dwFlags & HCF_HIGHCONTRASTON != 0
    {
        return (bg, chrome, fg, highlight);
    }
    const DWM: &str = r"Software\Microsoft\Windows\DWM";
    const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    let dwm_accent = preference(DWM, "AccentColor").map(|v| {
        let [r, g, b, _] = v.to_le_bytes();
        [r, g, b]
    });
    let mut accent = dwm_accent.unwrap_or(highlight);
    if let Some((base, ink, selected)) = windows_ui_colors() {
        bg = base;
        fg = ink;
        accent = selected;
    }
    // Classic Win32 window colors can stay light when Windows apps use dark mode.
    if let Some(light) = preference(PERSONALIZE, "AppsUseLightTheme") {
        if dark(bg) != (light == 0) {
            (bg, fg) = if light == 0 {
                ([0; 3], [255; 3])
            } else {
                ([255; 3], [0; 3])
            };
        }
    }
    if preference(DWM, "ColorPrevalence") == Some(1) {
        chrome = dwm_accent.unwrap_or(accent);
    } else if dark(bg) != dark(chrome) {
        chrome = mix(bg, fg, 0.10);
    }
    (bg, chrome, fg, accent)
}

#[cfg(windows)]
fn windows_ui_colors() -> Option<(Rgb, Rgb, Rgb)> {
    use windows::UI::ViewManagement::{UIColorType, UISettings};
    let settings = UISettings::new().ok()?;
    let read = |id| {
        let c = settings.GetColorValue(id).ok()?;
        Some([c.R, c.G, c.B])
    };
    Some((
        read(UIColorType::Background)?,
        read(UIColorType::Foreground)?,
        read(UIColorType::Accent)?,
    ))
}
pub(super) fn update(_frame: &impl WxWidget) -> bool {
    let mut surface = system_color(SystemColour::Window);
    let mut chrome = system_color(SystemColour::BtnFace);
    let mut ink = system_color(SystemColour::WindowText);
    #[allow(unused_mut)]
    let mut accent =
        crate::gtk_native::accent_colour().unwrap_or_else(|| system_color(SystemColour::Highlight));
    #[cfg(windows)]
    {
        (surface, chrome, ink, accent) = windows_colors((surface, chrome, ink), accent);
    }
    #[cfg(target_os = "linux")]
    {
        if let Some((base, background, text, selected)) = crate::gtk_native::theme_surfaces(_frame)
        {
            (surface, chrome, ink) = (base, background, text);
            if SETTINGS.get().mode == Mode::System {
                accent = selected.unwrap_or(accent);
            }
        }
        if crate::gtk_native::prefers_dark() == Some(true) && !dark(surface) {
            let c = crate::gtk_native::title_bar_colours().filter(|c| dark(c.active));
            chrome = c.as_ref().map_or([30, 30, 30], |c| c.active);
            surface = mix(chrome, [0; 3], 0.26);
            ink = c.map_or([245; 3], |c| c.text);
        }
    }
    let next = Palette::new(SETTINGS.get(), (surface, chrome, ink), accent);
    CURRENT.replace(Some(next)) != Some(next)
}
pub fn palette() -> Palette {
    CURRENT.get().unwrap_or_else(|| {
        Palette::new(
            Settings::default(),
            ([255; 3], [232, 236, 242], [35, 50, 74]),
            [53, 132, 228],
        )
    })
}
impl Palette {
    fn new(settings: Settings, system: (Rgb, Rgb, Rgb), automatic: Rgb) -> Self {
        let mode = settings.mode;
        let (choice, accent) = match settings.accent {
            Accent::Preset(i) if (1..=ACCENTS.len()).contains(&(i as usize)) => {
                (settings.accent, ACCENTS[i as usize - 1])
            }
            Accent::Custom(rgb) => (settings.accent, rgb),
            _ => (Accent::default(), automatic),
        };
        let (surface, automatic_chrome, ink) = match mode {
            Mode::Classic => ([255; 3], [232, 236, 242], [35, 50, 74]),
            Mode::Dark => ([27, 28, 31], [9, 10, 12], [237, 239, 244]),
            Mode::System => system,
        };
        // The title, tabs and workspace use the exact choice. Tint the ribbon
        // lightly so the mode's text, icons and syntax colors stay legible.
        let interface = settings.interface;
        let chrome = interface.unwrap_or(automatic_chrome);
        let chrome_ink = if interface.is_some() || dark(chrome) == dark(ink) {
            contrast_ink(chrome)
        } else {
            ink
        };
        let surface = interface.map_or(surface, |rgb| mix(surface, rgb, 0.18));
        let classic = mode == Mode::Classic && interface.is_none();
        let edge = if classic {
            [211, 220, 233]
        } else {
            mix(surface, ink, 0.22)
        };
        let band = if classic && choice == Accent::default() {
            [238, 243, 252]
        } else {
            mix(surface, accent, if dark(surface) { 0.18 } else { 0.10 })
        };
        Self {
            mode,
            choice,
            surface,
            chrome,
            chrome_ink,
            interface,
            automatic_chrome,
            ink,
            edge,
            band,
            accent,
            automatic,
            system,
        }
    }
    pub fn dark(self) -> bool {
        dark(self.surface)
    }
    pub fn customized(self) -> bool {
        self.mode != Mode::Classic || self.choice != Accent::default() || self.interface.is_some()
    }
    // Tick labels cross both the ruler margin and its paper-colored area.
    pub fn ruler_margin(self) -> Rgb {
        self.interface
            .map_or(self.chrome, |rgb| mix(self.surface, rgb, 0.22))
    }
    pub fn surface(self, w: &impl WxWidget) {
        w.set_background_color(wx(self.surface));
        self.label(w);
    }
    pub fn chrome(self, w: &impl WxWidget) {
        w.set_background_color(wx(self.chrome));
        w.set_foreground_color(wx(self.chrome_ink));
    }
    pub fn label(self, w: &impl WxWidget) {
        w.set_foreground_color(wx(self.ink));
    }
}

// Preview each theme with the current accent. Swatches use the same colour
// table as the saved settings and scale with the other ribbon artwork.
pub(super) fn icon(action: Action, w: u32, h: u32, state: face::State) -> Option<Rc<[u8]>> {
    if !matches!(
        action,
        Action::Theme(_)
            | Action::AutomaticAccent
            | Action::CustomAccent
            | Action::CustomInterface
            | Action::AutomaticInterface
    ) {
        return None;
    }
    let p = palette();
    let mut img = tiny_skia::Pixmap::new(w, h)?;
    let mut rect = |x: f32, y: f32, width: f32, height: f32, [r, g, b]: Rgb| {
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(r, g, b, 255);
        let (w, h) = (w as f32, h as f32);
        if let Some(bounds) = tiny_skia::Rect::from_xywh(
            (x * w).round(),
            (y * h).round(),
            (width * w).round(),
            (height * h).round(),
        ) {
            img.fill_rect(bounds, &paint, tiny_skia::Transform::identity(), None);
        }
    };
    match action {
        Action::Theme(mode) => {
            let sample = Palette::new(
                Settings {
                    mode,
                    accent: p.choice,
                    interface: p.interface,
                },
                p.system,
                p.automatic,
            );
            rect(0., 0., 1., 1., mix(p.ink, p.surface, 0.5));
            rect(0.02, 0.03, 0.96, 0.94, sample.chrome);
            rect(0.02, 0.19, 0.96, 0.22, sample.surface);
            rect(0.08, 0.25, 0.22, 0.09, sample.accent);
            rect(0.36, 0.25, 0.13, 0.09, sample.edge);
            rect(0.29, 0.50, 0.42, 0.47, [255; 3]);
            for y in [0.61, 0.73, 0.85] {
                rect(0.35, y, 0.3, 0.05, [156, 164, 180]);
            }
        }
        Action::AutomaticAccent => swatch(&mut img, p.automatic, p, state)?,
        Action::AutomaticInterface => swatch(&mut img, p.automatic_chrome, p, state)?,
        Action::CustomInterface => swatch(&mut img, p.chrome, p, state)?,
        Action::CustomAccent => {
            // Preview the active accent even when Automatic is selected.
            swatch(
                &mut img,
                p.accent,
                p,
                face::State {
                    selected: true,
                    ..state
                },
            )?;
        }
        _ => unreachable!(),
    }
    // The ribbon compositor accepts straight alpha, while tiny-skia stores
    // premultiplied pixels. Convert the antialiased edges before blending.
    let pixels = img
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let c = pixel.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect::<Vec<_>>();
    Some(pixels.into())
}

fn swatch(img: &mut tiny_skia::Pixmap, rgb: Rgb, p: Palette, state: face::State) -> Option<()> {
    use tiny_skia::{FillRule, Paint, PathBuilder, Stroke, Transform};
    let (x, y) = (img.width() as f32 / 2., img.height() as f32 / 2.);
    let scale = x.min(y) / 17.;
    let circle = |radius| PathBuilder::from_circle(x, y, radius * scale);
    let paint = |[r, g, b]: Rgb| {
        let mut brush = Paint::default();
        brush.set_color_rgba8(r, g, b, 255);
        brush
    };
    let line = |width| Stroke {
        width: width * scale,
        ..Default::default()
    };
    let transform = Transform::identity();
    let disk = circle(13.5)?;
    img.fill_path(&disk, &paint(rgb), FillRule::Winding, transform, None);
    if state.selected {
        let mut check = PathBuilder::new();
        check.move_to(x - 6. * scale, y);
        check.line_to(x - 2. * scale, y + 4. * scale);
        check.line_to(x + 6. * scale, y - 4. * scale);
        img.stroke_path(
            &check.finish()?,
            &paint(contrast_ink(rgb)),
            &line(2.4),
            transform,
            None,
        );
    }
    img.stroke_path(
        &disk,
        &paint(mix(rgb, p.ink, 0.24)),
        &line(1.),
        transform,
        None,
    );
    if state.selected || state.hot || state.pressed {
        let ring = if state.selected {
            mix(p.accent, p.ink, 0.3)
        } else {
            mix(p.surface, p.ink, 0.48)
        };
        img.stroke_path(&circle(16.)?, &paint(ring), &line(1.7), transform, None);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_accent_survives_restart_and_mode_changes() {
        let color = Accent::from_picker(Some("#10Ac5e")).unwrap();
        assert_eq!(color, Accent::Custom([16, 172, 94]));
        let data = serde_json::to_vec(&Settings {
            mode: Mode::Classic,
            accent: color,
            ..Settings::default()
        })
        .unwrap();
        let mut settings: Settings = serde_json::from_slice(&data).unwrap();
        for mode in [Mode::Classic, Mode::Dark, Mode::System] {
            settings.mode = mode;
            let p = Palette::new(settings, ([255; 3], [230; 3], [0; 3]), [8, 9, 10]);
            assert_eq!(p.accent, [16, 172, 94]);
            assert_eq!(p.choice, color);
            assert!(p.customized());
        }
        assert_eq!(Accent::from_picker(None).unwrap(), Accent::Preset(0));
        assert_eq!(
            Accent::from_picker(Some("#2E6AD4")).unwrap(),
            Accent::Preset(1)
        );
        let old: Settings = serde_json::from_str(r#"{"mode":"Dark","accent":3}"#).unwrap();
        assert_eq!(old.accent, Accent::Preset(3));
    }

    #[test]
    fn interface_and_accent_are_independent_and_persistent() {
        let mut s: Settings = serde_json::from_str(r#"{"mode":"Classic","accent":2}"#).unwrap();
        let resolve = |s| Palette::new(s, ([255; 3], [228; 3], [0; 3]), [0, 40, 160]);
        let original = resolve(s);
        assert_eq!(original.interface, None);
        for (color, ink) in [([15, 25, 75], [255; 3]), ([255, 238, 112], [0; 3])] {
            s.interface = Some(color);
            let saved = serde_json::to_vec(&s).unwrap();
            let p = resolve(serde_json::from_slice(&saved).unwrap());
            assert_eq!((p.chrome, p.chrome_ink), (color, ink));
            assert_eq!(p.accent, original.accent);
            assert_ne!(p.surface, original.surface);
            assert_eq!(
                resolve(Settings {
                    accent: Accent::Preset(1),
                    ..s
                })
                .chrome,
                color
            );
        }
        s.interface = None;
        assert_eq!(resolve(s), original);
    }

    #[test]
    fn more_colors_previews_the_checked_active_accent() {
        let active = icon(
            Action::AutomaticAccent,
            34,
            34,
            face::State {
                selected: true,
                ..Default::default()
            },
        );
        assert_eq!(
            icon(Action::CustomAccent, 34, 34, Default::default()),
            active
        );
    }

    #[test]
    fn round_swatches_keep_transparent_corners_at_both_scales() {
        for scale in [1, 2] {
            for action in [
                Action::AutomaticAccent,
                Action::CustomAccent,
                Action::AutomaticInterface,
                Action::CustomInterface,
            ] {
                let w = 34 * scale;
                let h = 34 * scale;
                for selected in [false, true] {
                    let rgba = icon(
                        action,
                        w,
                        h,
                        face::State {
                            selected,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                    let alpha = |x: u32, y: u32| rgba[((y * w + x) * 4 + 3) as usize];
                    assert_eq!(alpha(w / 2, h / 2), 255);
                    for x in [0, w - 1] {
                        for y in [0, h - 1] {
                            assert_eq!(alpha(x, y), 0);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn selecting_system_restores_native_colors_and_title_contrast() {
        let mut settings = Settings {
            mode: Mode::Dark,
            accent: Accent::Custom([255, 128, 30]),
            interface: Some([220, 230, 240]),
        };
        settings.set_mode(Mode::System);
        let native = ([255; 3], [10, 40, 80], [0; 3]);
        let p = Palette::new(settings, native, [0, 120, 212]);
        assert_eq!((p.surface, p.chrome, p.ink), native);
        assert_eq!(p.chrome_ink, [255; 3]);
        assert_eq!(p.accent, [0, 120, 212]);
    }

    #[test]
    fn system_follows_desktop_while_manual_accent_stays_fixed() {
        let system = Settings {
            mode: Mode::System,
            accent: Accent::Preset(2),
            ..Settings::default()
        };
        let light = Palette::new(system, ([255; 3], [240; 3], [15; 3]), [0, 40, 160]);
        let dark = Palette::new(system, ([20; 3], [10; 3], [240; 3]), [255, 80, 120]);
        assert!(!light.dark());
        assert!(dark.dark());
        assert_eq!(dark.ink, [240; 3]);
        assert_eq!(dark.accent, light.accent);
        let auto = Palette::new(
            Settings {
                accent: Accent::default(),
                ..system
            },
            dark.system,
            dark.automatic,
        );
        assert_eq!(auto.accent, [255, 80, 120]);
    }

    #[test]
    fn theme_preferences_round_trip_and_unknown_swatch_falls_back() {
        for mode in [Mode::Classic, Mode::Dark, Mode::System] {
            for accent in 0..=ACCENTS.len() as u8 {
                let accent = Accent::Preset(accent);
                let data = serde_json::to_vec(&Settings {
                    mode,
                    accent,
                    ..Settings::default()
                })
                .unwrap();
                let restored: Settings = serde_json::from_slice(&data).unwrap();
                assert_eq!((restored.mode, restored.accent), (mode, accent));
            }
        }
        let p = Palette::new(
            Settings {
                mode: Mode::Dark,
                accent: Accent::Preset(255),
                ..Settings::default()
            },
            ([255; 3], [245; 3], [0; 3]),
            [1, 2, 3],
        );
        assert_eq!(p.choice, Accent::default());
        assert_eq!(p.accent, [1, 2, 3]);
        assert!(p.dark() && !dark(p.ink));
    }
}
