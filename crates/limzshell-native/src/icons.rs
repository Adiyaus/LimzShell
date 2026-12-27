use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
    D2D_POINT_2F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1Factory1, ID2D1GeometrySink, ID2D1PathGeometry1, ID2D1SolidColorBrush,
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_ELLIPSE,
    D2D1_QUADRATIC_BEZIER_SEGMENT, D2D1_SWEEP_DIRECTION_CLOCKWISE,
    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};

use crate::gpu::SharedGraphicsDevice;
use crate::layout::RectF;
use crate::theme::Rgba;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum LucideIcon {
    // Dock & Control Center
    Wifi = 0,
    WifiOff,
    Bluetooth,
    BluetoothOff,
    Volume2,
    Volume1,
    VolumeX,
    Sun,
    Mic,
    MicOff,
    Settings,
    SlidersHorizontal,
    ChevronUp,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ArrowLeft,
    RefreshCw,
    Lock,
    Moon,
    RotateCw,
    Power,
    X,
    // Left Island & Weather
    Cpu,
    MemoryStick,
    Coffee,
    Camera,
    MapPin,
    Cloud,
    CloudRain,
    CloudSun,
    CloudSnow,
    CloudLightning,
    CloudFog,
    Wind,
    Droplets,
    Thermometer,
    // Top Pill & WinSearch
    Search,
    Play,
    Pause,
    SkipBack,
    SkipForward,
    Timer,
    Bell,
    BellOff,
    Paperclip,
    Folder,
    Pin,
    Battery,
    BatteryCharging,
    Music,
    Check,
    AppWindow,
    Headphones,
    Speaker,
    Monitor,
    ExternalLink,
}

impl LucideIcon {
    pub const ALL: [LucideIcon; 57] = [
        Self::Wifi,
        Self::WifiOff,
        Self::Bluetooth,
        Self::BluetoothOff,
        Self::Volume2,
        Self::Volume1,
        Self::VolumeX,
        Self::Sun,
        Self::Mic,
        Self::MicOff,
        Self::Settings,
        Self::SlidersHorizontal,
        Self::ChevronUp,
        Self::ChevronDown,
        Self::ChevronLeft,
        Self::ChevronRight,
        Self::ArrowLeft,
        Self::RefreshCw,
        Self::Lock,
        Self::Moon,
        Self::RotateCw,
        Self::Power,
        Self::X,
        Self::Cpu,
        Self::MemoryStick,
        Self::Coffee,
        Self::Camera,
        Self::MapPin,
        Self::Cloud,
        Self::CloudRain,
        Self::CloudSun,
        Self::CloudSnow,
        Self::CloudLightning,
        Self::CloudFog,
        Self::Wind,
        Self::Droplets,
        Self::Thermometer,
        Self::Search,
        Self::Play,
        Self::Pause,
        Self::SkipBack,
        Self::SkipForward,
        Self::Timer,
        Self::Bell,
        Self::BellOff,
        Self::Paperclip,
        Self::Folder,
        Self::Pin,
        Self::Battery,
        Self::BatteryCharging,
        Self::Music,
        Self::Check,
        Self::AppWindow,
        Self::Headphones,
        Self::Speaker,
        Self::Monitor,
        Self::ExternalLink,
    ];
}

#[derive(Debug, Clone, Copy)]
pub enum SvgPrimitive {
    Path(&'static str),
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        filled: bool,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
    },
    Polyline(&'static [(f32, f32)]),
}

/// Canonical 24x24 Lucide / LimzShell v1.7.1 vector primitives.
pub fn icon_primitives(icon: LucideIcon) -> &'static [SvgPrimitive] {
    use SvgPrimitive::*;
    match icon {
        LucideIcon::Wifi => &[
            Path("M2 8.82a15 15 0 0 1 20 0"),
            Path("M5 12.859a10 10 0 0 1 14 0"),
            Path("M8.5 16.429a5 5 0 0 1 7 0"),
            Circle {
                cx: 12.0,
                cy: 20.0,
                r: 1.0,
                filled: true,
            },
        ],
        LucideIcon::WifiOff => &[
            Path("M2 8.82a15 15 0 0 1 4.177-2.643"),
            Path("M10.66 5c4.016-.364 8.14.91 11.34 3.82"),
            Path("M5 12.859a10 10 0 0 1 5.17-2.69"),
            Path("M16.72 11.06a10.94 10.94 0 0 1 2.28 1.8"),
            Path("M8.5 16.429a5 5 0 0 1 7 0"),
            Circle {
                cx: 12.0,
                cy: 20.0,
                r: 1.0,
                filled: true,
            },
            Line {
                x1: 2.0,
                y1: 2.0,
                x2: 22.0,
                y2: 22.0,
            },
        ],
        LucideIcon::Bluetooth => &[Path("m7 7 10 10-5 5V2l5 5L7 17")],
        LucideIcon::BluetoothOff => &[
            Path("m17 17-5 5V12l-5 5"),
            Path("m2 2 20 20"),
            Path("M14.5 9.5 17 7l-5-5v4.5"),
        ],
        LucideIcon::Volume2 => &[
            Path("M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"),
            Path("M16 9a5 5 0 0 1 0 6"),
            Path("M19.364 18.364a9 9 0 0 0 0-12.728"),
        ],
        LucideIcon::Volume1 => &[
            Path("M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"),
            Path("M16 9a5 5 0 0 1 0 6"),
        ],
        LucideIcon::VolumeX => &[
            Path("M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"),
            Line {
                x1: 22.0,
                y1: 9.0,
                x2: 16.0,
                y2: 15.0,
            },
            Line {
                x1: 16.0,
                y1: 9.0,
                x2: 22.0,
                y2: 15.0,
            },
        ],
        LucideIcon::Sun => &[
            Circle {
                cx: 12.0,
                cy: 12.0,
                r: 4.0,
                filled: false,
            },
            Path("M12 2v2"),
            Path("M12 20v2"),
            Path("m4.93 4.93 1.41 1.41"),
            Path("m17.66 17.66 1.41 1.41"),
            Path("M2 12h2"),
            Path("M20 12h2"),
            Path("m6.34 17.66-1.41 1.41"),
            Path("m19.07 4.93-1.41 1.41"),
        ],
        LucideIcon::Mic => &[
            Path("M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"),
            Path("M19 10v2a7 7 0 0 1-14 0v-2"),
            Line {
                x1: 12.0,
                y1: 19.0,
                x2: 12.0,
                y2: 22.0,
            },
        ],
        LucideIcon::MicOff => &[
            Line {
                x1: 2.0,
                y1: 2.0,
                x2: 22.0,
                y2: 22.0,
            },
            Path("M18.89 13.23A7.12 7.12 0 0 0 19 12v-2"),
            Path("M5 10v2a7 7 0 0 0 12 5"),
            Path("M15 9.34V5a3 3 0 0 0-5.68-1.33"),
            Path("M9 9v3a3 3 0 0 0 5.12 2.12"),
            Line {
                x1: 12.0,
                y1: 19.0,
                x2: 12.0,
                y2: 22.0,
            },
        ],
        LucideIcon::Settings => &[
            Path("M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"),
            Circle {
                cx: 12.0,
                cy: 12.0,
                r: 3.0,
                filled: false,
            },
        ],
        LucideIcon::SlidersHorizontal => &[
            Line { x1: 21.0, y1: 4.0, x2: 14.0, y2: 4.0 },
            Line { x1: 10.0, y1: 4.0, x2: 3.0, y2: 4.0 },
            Line { x1: 21.0, y1: 12.0, x2: 12.0, y2: 12.0 },
            Line { x1: 8.0, y1: 12.0, x2: 3.0, y2: 12.0 },
            Line { x1: 21.0, y1: 20.0, x2: 16.0, y2: 20.0 },
            Line { x1: 12.0, y1: 20.0, x2: 3.0, y2: 20.0 },
            Line { x1: 14.0, y1: 2.0, x2: 14.0, y2: 6.0 },
            Line { x1: 8.0, y1: 10.0, x2: 8.0, y2: 14.0 },
            Line { x1: 16.0, y1: 18.0, x2: 16.0, y2: 22.0 },
        ],
        LucideIcon::ChevronUp => &[Path("m18 15-6-6-6 6")],
        LucideIcon::ChevronDown => &[Path("m6 9 6 6 6-6")],
        LucideIcon::ChevronLeft => &[Path("m15 18-6-6 6-6")],
        LucideIcon::ChevronRight => &[Path("m9 18 6-6-6-6")],
        LucideIcon::ArrowLeft => &[Path("m12 19-7-7 7-7"), Path("M19 12H5")],
        LucideIcon::RefreshCw => &[
            Path("M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"),
            Path("M21 3v5h-5"),
            Path("M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"),
            Path("M8 16H3v5"),
        ],
        LucideIcon::Lock => &[
            Rect {
                x: 3.0,
                y: 11.0,
                w: 18.0,
                h: 11.0,
                rx: 2.0,
            },
            Path("M7 11V7a5 5 0 0 1 10 0v4"),
        ],
        LucideIcon::Moon => &[Path("M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z")],
        LucideIcon::RotateCw => &[
            Path("M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8"),
            Path("M21 3v5h-5"),
        ],
        LucideIcon::Power => &[
            Path("M12 2v10"),
            Path("M18.4 6.6a9 9 0 1 1-12.77.04"),
        ],
        LucideIcon::X => &[Path("M18 6 6 18"), Path("m6 6 12 12")],
        LucideIcon::Cpu => &[
            Rect { x: 4.0, y: 4.0, w: 16.0, h: 16.0, rx: 2.0 },
            Rect { x: 9.0, y: 9.0, w: 6.0, h: 6.0, rx: 1.0 },
            Path("M15 2v2"),
            Path("M15 20v2"),
            Path("M2 15h2"),
            Path("M2 9h2"),
            Path("M20 15h2"),
            Path("M20 9h2"),
            Path("M9 2v2"),
            Path("M9 20v2"),
        ],
        LucideIcon::MemoryStick => &[
            Path("M6 19v-3"),
            Path("M10 19v-3"),
            Path("M14 19v-3"),
            Path("M18 19v-3"),
            Path("M8 11V9"),
            Path("M16 11V9"),
            Path("M12 11V9"),
            Path("M2 15h20"),
            Path("M2 7a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v1.1a2 2 0 0 0 0 3.837V17a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-5.1a2 2 0 0 0 0-3.837Z"),
        ],
        LucideIcon::Coffee => &[
            Path("M10 2v2"),
            Path("M14 2v2"),
            Path("M16 8a1 1 0 0 1 1 1v8a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4V9a1 1 0 0 1 1-1h14a4 4 0 1 1 0 8h-1"),
            Path("M6 2v2"),
        ],
        LucideIcon::Camera => &[
            Path("M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z"),
            Circle { cx: 12.0, cy: 13.0, r: 3.0, filled: false },
        ],
        LucideIcon::MapPin => &[
            Path("M20 10c0 4.993-5.539 10.193-7.399 11.799a1 1 0 0 1-1.202 0C9.539 20.193 4 14.993 4 10a8 8 0 0 1 16 0"),
            Circle { cx: 12.0, cy: 10.0, r: 3.0, filled: false },
        ],
        LucideIcon::Cloud => &[Path("M17.5 19H9a7 7 0 1 1 6.71-9h1.79a4.5 4.5 0 1 1 0 9Z")],
        LucideIcon::CloudRain => &[
            Path("M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242"),
            Path("M16 14v6"),
            Path("M8 14v6"),
            Path("M12 16v6"),
        ],
        LucideIcon::CloudSun => &[
            Path("M12 2v2"),
            Path("m4.93 4.93 1.41 1.41"),
            Path("M20 12h2"),
            Path("m19.07 4.93-1.41 1.41"),
            Path("M15.947 12.65a4 4 0 0 0-5.925-4.128"),
            Path("M13 22H7a5 5 0 1 1 4.9-6H13a3 3 0 0 1 0 6Z"),
        ],
        LucideIcon::CloudSnow => &[
            Path("M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242"),
            Circle { cx: 8.0, cy: 16.0, r: 0.9, filled: true },
            Circle { cx: 8.0, cy: 20.0, r: 0.9, filled: true },
            Circle { cx: 12.0, cy: 18.0, r: 0.9, filled: true },
            Circle { cx: 12.0, cy: 22.0, r: 0.9, filled: true },
            Circle { cx: 16.0, cy: 16.0, r: 0.9, filled: true },
            Circle { cx: 16.0, cy: 20.0, r: 0.9, filled: true },
        ],
        LucideIcon::CloudLightning => &[
            Path("M6 16.326A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 .5 8.973"),
            Path("m13 12-3 5h4l-3 5"),
        ],
        LucideIcon::CloudFog => &[
            Path("M4 14.899A7 7 0 1 1 15.71 8h1.79a4.5 4.5 0 0 1 2.5 8.242"),
            Path("M16 17H7"),
            Path("M17 21H9"),
        ],
        LucideIcon::Wind => &[
            Path("M12.8 19.6A2 2 0 1 0 14 16H2"),
            Path("M17.5 8a2.5 2.5 0 1 1 2 4H2"),
            Path("M9.8 4.4A2 2 0 1 1 11 8H2"),
        ],
        LucideIcon::Droplets => &[
            Path("M7 16.3c2.2 0 4-1.83 4-4.05 0-1.16-.57-2.26-1.71-3.19S7.29 6.75 7 5.3c-.29 1.45-1.14 2.84-2.29 3.76S3 11.1 3 12.25c0 2.22 1.8 4.05 4 4.05z"),
            Path("M12.56 6.6A10.97 10.97 0 0 0 14 3.02c.5 2.5 2 4.9 4 6.5s3 3.5 3 5.5a6.98 6.98 0 0 1-11.91 4.97"),
        ],
        LucideIcon::Thermometer => &[Path("M14 4v10.54a4 4 0 1 1-4 0V4a2 2 0 0 1 4 0Z")],
        LucideIcon::Search => &[
            Circle { cx: 11.0, cy: 11.0, r: 8.0, filled: false },
            Path("m21 21-4.3-4.3"),
        ],
        LucideIcon::Play => &[Path("m6 3 14 9-14 9V3z")],
        LucideIcon::Pause => &[
            Rect { x: 14.0, y: 4.0, w: 4.0, h: 16.0, rx: 1.0 },
            Rect { x: 6.0, y: 4.0, w: 4.0, h: 16.0, rx: 1.0 },
        ],
        LucideIcon::SkipBack => &[
            Path("M19 20 9 12l10-8v16Z"),
            Line { x1: 5.0, y1: 19.0, x2: 5.0, y2: 5.0 },
        ],
        LucideIcon::SkipForward => &[
            Path("M5 4l10 8-10 8V4Z"),
            Line { x1: 19.0, y1: 5.0, x2: 19.0, y2: 19.0 },
        ],
        LucideIcon::Timer => &[
            Line { x1: 10.0, y1: 2.0, x2: 14.0, y2: 2.0 },
            Line { x1: 12.0, y1: 14.0, x2: 15.0, y2: 11.0 },
            Circle { cx: 12.0, cy: 14.0, r: 8.0, filled: false },
        ],
        LucideIcon::Bell => &[
            Path("M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"),
            Path("M10.3 21a1.94 1.94 0 0 0 3.4 0"),
        ],
        LucideIcon::BellOff => &[
            Path("M8.7 3A6 6 0 0 1 18 8a21.3 21.3 0 0 0 .6 5"),
            Path("M17 17H3s3-2 3-9a4.67 4.67 0 0 1 .3-1.7"),
            Path("M10.3 21a1.94 1.94 0 0 0 3.4 0"),
            Line { x1: 2.0, y1: 2.0, x2: 22.0, y2: 22.0 },
        ],
        LucideIcon::Paperclip => &[
            Path("m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48"),
        ],
        LucideIcon::Folder => &[
            Path("M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"),
        ],
        LucideIcon::Pin => &[
            Path("M12 17v5"),
            Path("M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"),
        ],
        LucideIcon::Battery => &[
            Rect { x: 2.0, y: 7.0, w: 16.0, h: 10.0, rx: 2.0 },
            Line { x1: 22.0, y1: 11.0, x2: 22.0, y2: 13.0 },
        ],
        LucideIcon::BatteryCharging => &[
            Path("M15 7h1a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-2"),
            Path("M6 7H4a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2h1"),
            Path("m11 7-3 5h4l-3 5"),
            Line { x1: 22.0, y1: 11.0, x2: 22.0, y2: 13.0 },
        ],
        LucideIcon::Music => &[
            Path("M9 18V5l12-2v13"),
            Circle { cx: 6.0, cy: 18.0, r: 3.0, filled: false },
            Circle { cx: 18.0, cy: 16.0, r: 3.0, filled: false },
        ],
        LucideIcon::Check => &[Polyline(&[(20.0, 6.0), (9.0, 17.0), (4.0, 12.0)])],
        LucideIcon::AppWindow => &[
            Rect { x: 2.0, y: 4.0, w: 20.0, h: 16.0, rx: 2.0 },
            Path("M10 4v4"),
            Path("M2 8h20"),
            Path("M6 4v4"),
        ],
        LucideIcon::Headphones => &[
            Path("M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3"),
        ],
        LucideIcon::Speaker => &[
            Rect { x: 4.0, y: 2.0, w: 16.0, h: 20.0, rx: 2.0 },
            Circle { cx: 12.0, cy: 6.0, r: 0.9, filled: true },
            Circle { cx: 12.0, cy: 14.0, r: 4.0, filled: false },
            Circle { cx: 12.0, cy: 14.0, r: 0.9, filled: true },
        ],
        LucideIcon::Monitor => &[
            Rect { x: 2.0, y: 3.0, w: 20.0, h: 14.0, rx: 2.0 },
            Line { x1: 8.0, y1: 21.0, x2: 16.0, y2: 21.0 },
            Line { x1: 12.0, y1: 17.0, x2: 12.0, y2: 21.0 },
        ],
        LucideIcon::ExternalLink => &[
            Path("M15 3h6v6"),
            Path("M10 14 21 3"),
            Path("M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"),
        ],
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathCmd {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    CubicTo {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x: f32,
        y: f32,
    },
    QuadTo {
        x1: f32,
        y1: f32,
        x: f32,
        y: f32,
    },
    ArcTo {
        rx: f32,
        ry: f32,
        rot: f32,
        large_arc: bool,
        sweep: bool,
        x: f32,
        y: f32,
    },
    Close,
}

struct SvgCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> SvgCursor<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws_comma(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_whitespace() || b == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn has_number(&mut self) -> bool {
        self.skip_ws_comma();
        matches!(self.peek(), Some(b'0'..=b'9' | b'+' | b'-' | b'.'))
    }

    fn next_cmd(&mut self) -> Option<u8> {
        self.skip_ws_comma();
        let b = self.peek()?;
        if b.is_ascii_alphabetic() {
            self.pos += 1;
            Some(b)
        } else {
            None
        }
    }

    fn next_f32(&mut self) -> Result<f32, String> {
        self.skip_ws_comma();
        let start = self.pos;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.pos += 1;
        }
        let mut saw_digit = false;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            saw_digit = true;
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                saw_digit = true;
                self.pos += 1;
            }
        }
        if !saw_digit {
            return Err(format!("expected number at byte {start}"));
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|e| format!("utf8 error: {e}"))?;
        let val = slice
            .parse::<f32>()
            .map_err(|e| format!("parse f32 '{slice}': {e}"))?;
        if !val.is_finite() {
            return Err(format!("non-finite f32 '{slice}'"));
        }
        Ok(val)
    }

    fn next_flag(&mut self) -> Result<bool, String> {
        self.skip_ws_comma();
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                Ok(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Ok(true)
            }
            other => Err(format!(
                "expected SVG arc flag at byte {}: {other:?}",
                self.pos
            )),
        }
    }
}

/// Parses an SVG path `d` string into absolute `PathCmd` operations.
pub fn parse_svg_path_commands(d: &str) -> Result<Vec<PathCmd>, String> {
    let mut cur = SvgCursor::new(d);
    let mut cmds = Vec::new();
    let mut x = 0.0_f32;
    let mut y = 0.0_f32;
    let mut start_x = 0.0_f32;
    let mut start_y = 0.0_f32;
    let mut last_ctrl: Option<(f32, f32)> = None;
    let mut last_cmd = 0u8;

    while let Some(cmd) = cur.next_cmd() {
        match cmd {
            b'M' | b'm' => {
                let rel = cmd == b'm';
                let mut first = true;
                while cur.has_number() {
                    let nx = cur.next_f32()? + if rel { x } else { 0.0 };
                    let ny = cur.next_f32()? + if rel { y } else { 0.0 };
                    x = nx;
                    y = ny;
                    if first {
                        start_x = x;
                        start_y = y;
                        cmds.push(PathCmd::MoveTo(x, y));
                        first = false;
                    } else {
                        cmds.push(PathCmd::LineTo(x, y));
                    }
                    last_ctrl = None;
                }
            }
            b'L' | b'l' => {
                let rel = cmd == b'l';
                while cur.has_number() {
                    x = cur.next_f32()? + if rel { x } else { 0.0 };
                    y = cur.next_f32()? + if rel { y } else { 0.0 };
                    cmds.push(PathCmd::LineTo(x, y));
                    last_ctrl = None;
                }
            }
            b'H' | b'h' => {
                let rel = cmd == b'h';
                while cur.has_number() {
                    x = cur.next_f32()? + if rel { x } else { 0.0 };
                    cmds.push(PathCmd::LineTo(x, y));
                    last_ctrl = None;
                }
            }
            b'V' | b'v' => {
                let rel = cmd == b'v';
                while cur.has_number() {
                    y = cur.next_f32()? + if rel { y } else { 0.0 };
                    cmds.push(PathCmd::LineTo(x, y));
                    last_ctrl = None;
                }
            }
            b'C' | b'c' => {
                let rel = cmd == b'c';
                while cur.has_number() {
                    let ox = if rel { x } else { 0.0 };
                    let oy = if rel { y } else { 0.0 };
                    let x1 = cur.next_f32()? + ox;
                    let y1 = cur.next_f32()? + oy;
                    let x2 = cur.next_f32()? + ox;
                    let y2 = cur.next_f32()? + oy;
                    let nx = cur.next_f32()? + ox;
                    let ny = cur.next_f32()? + oy;
                    cmds.push(PathCmd::CubicTo {
                        x1,
                        y1,
                        x2,
                        y2,
                        x: nx,
                        y: ny,
                    });
                    last_ctrl = Some((x2, y2));
                    x = nx;
                    y = ny;
                }
            }
            b'S' | b's' => {
                let rel = cmd == b's';
                while cur.has_number() {
                    let (x1, y1) = match (last_cmd, last_ctrl) {
                        (b'C' | b'c' | b'S' | b's', Some((cx, cy))) => (2.0 * x - cx, 2.0 * y - cy),
                        _ => (x, y),
                    };
                    let ox = if rel { x } else { 0.0 };
                    let oy = if rel { y } else { 0.0 };
                    let x2 = cur.next_f32()? + ox;
                    let y2 = cur.next_f32()? + oy;
                    let nx = cur.next_f32()? + ox;
                    let ny = cur.next_f32()? + oy;
                    cmds.push(PathCmd::CubicTo {
                        x1,
                        y1,
                        x2,
                        y2,
                        x: nx,
                        y: ny,
                    });
                    last_ctrl = Some((x2, y2));
                    x = nx;
                    y = ny;
                }
            }
            b'Q' | b'q' => {
                let rel = cmd == b'q';
                while cur.has_number() {
                    let ox = if rel { x } else { 0.0 };
                    let oy = if rel { y } else { 0.0 };
                    let x1 = cur.next_f32()? + ox;
                    let y1 = cur.next_f32()? + oy;
                    let nx = cur.next_f32()? + ox;
                    let ny = cur.next_f32()? + oy;
                    cmds.push(PathCmd::QuadTo {
                        x1,
                        y1,
                        x: nx,
                        y: ny,
                    });
                    last_ctrl = Some((x1, y1));
                    x = nx;
                    y = ny;
                }
            }
            b'A' | b'a' => {
                let rel = cmd == b'a';
                while cur.has_number() {
                    let rx = cur.next_f32()?.abs();
                    let ry = cur.next_f32()?.abs();
                    let rot = cur.next_f32()?;
                    let large_arc = cur.next_flag()?;
                    let sweep = cur.next_flag()?;
                    let nx = cur.next_f32()? + if rel { x } else { 0.0 };
                    let ny = cur.next_f32()? + if rel { y } else { 0.0 };
                    cmds.push(PathCmd::ArcTo {
                        rx,
                        ry,
                        rot,
                        large_arc,
                        sweep,
                        x: nx,
                        y: ny,
                    });
                    x = nx;
                    y = ny;
                    last_ctrl = None;
                }
            }
            b'Z' | b'z' => {
                cmds.push(PathCmd::Close);
                x = start_x;
                y = start_y;
                last_ctrl = None;
            }
            other => return Err(format!("unsupported SVG command '{}'", other as char)),
        }
        last_cmd = cmd;
    }

    Ok(cmds)
}

struct CachedIconGeometry {
    stroke_geom: ID2D1PathGeometry1,
    filled_dots: Vec<(f32, f32, f32)>,
}

/// Process-wide cache of all `LucideIcon` `ID2D1PathGeometry1` instances (rebuilt on device lost).
pub struct IconCache {
    items: Vec<CachedIconGeometry>,
}

impl IconCache {
    pub fn build(factory: &ID2D1Factory1) -> Result<Self, String> {
        let mut items = Vec::with_capacity(LucideIcon::ALL.len());
        for icon in LucideIcon::ALL {
            let geom = build_icon_geometry(factory, icon)?;
            items.push(geom);
        }
        Ok(Self { items })
    }

    fn get(&self, icon: LucideIcon) -> Option<&CachedIconGeometry> {
        self.items.get(icon as usize)
    }
}

fn build_icon_geometry(
    factory: &ID2D1Factory1,
    icon: LucideIcon,
) -> Result<CachedIconGeometry, String> {
    let path_geom: ID2D1PathGeometry1 = unsafe { factory.CreatePathGeometry() }
        .map_err(|e| format!("CreatePathGeometry({icon:?}) failed: {e}"))?;
    let sink: ID2D1GeometrySink = unsafe { path_geom.Open() }
        .map_err(|e| format!("PathGeometry::Open({icon:?}) failed: {e}"))?;
    let mut filled_dots = Vec::new();

    for prim in icon_primitives(icon) {
        match *prim {
            SvgPrimitive::Path(d) => {
                let cmds = parse_svg_path_commands(d)
                    .map_err(|e| format!("parse_svg_path({icon:?}): {e}"))?;
                emit_path_commands(&sink, &cmds);
            }
            SvgPrimitive::Circle { cx, cy, r, filled } => {
                if filled {
                    filled_dots.push((cx, cy, r));
                } else {
                    emit_circle_stroke(&sink, cx, cy, r);
                }
            }
            SvgPrimitive::Line { x1, y1, x2, y2 } => unsafe {
                sink.BeginFigure(D2D_POINT_2F { x: x1, y: y1 }, D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddLine(D2D_POINT_2F { x: x2, y: y2 });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            },
            SvgPrimitive::Rect { x, y, w, h, rx } => {
                emit_rounded_rect_stroke(&sink, x, y, w, h, rx);
            }
            SvgPrimitive::Polyline(pts) => {
                if let Some(&(x0, y0)) = pts.first() {
                    unsafe {
                        sink.BeginFigure(D2D_POINT_2F { x: x0, y: y0 }, D2D1_FIGURE_BEGIN_HOLLOW);
                        for &(px, py) in &pts[1..] {
                            sink.AddLine(D2D_POINT_2F { x: px, y: py });
                        }
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                }
            }
        }
    }

    unsafe {
        sink.Close()
            .map_err(|e| format!("PathGeometry::Close({icon:?}) failed: {e}"))?;
    }

    Ok(CachedIconGeometry {
        stroke_geom: path_geom,
        filled_dots,
    })
}

fn emit_path_commands(sink: &ID2D1GeometrySink, cmds: &[PathCmd]) {
    let mut figure_open = false;
    unsafe {
        for &cmd in cmds {
            match cmd {
                PathCmd::MoveTo(x, y) => {
                    if figure_open {
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    sink.BeginFigure(D2D_POINT_2F { x, y }, D2D1_FIGURE_BEGIN_HOLLOW);
                    figure_open = true;
                }
                PathCmd::LineTo(x, y) => {
                    if !figure_open {
                        sink.BeginFigure(D2D_POINT_2F { x, y }, D2D1_FIGURE_BEGIN_HOLLOW);
                        figure_open = true;
                    } else {
                        sink.AddLine(D2D_POINT_2F { x, y });
                    }
                }
                PathCmd::CubicTo {
                    x1,
                    y1,
                    x2,
                    y2,
                    x,
                    y,
                } => {
                    if figure_open {
                        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                            point1: D2D_POINT_2F { x: x1, y: y1 },
                            point2: D2D_POINT_2F { x: x2, y: y2 },
                            point3: D2D_POINT_2F { x, y },
                        });
                    }
                }
                PathCmd::QuadTo { x1, y1, x, y } => {
                    if figure_open {
                        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                            point1: D2D_POINT_2F { x: x1, y: y1 },
                            point2: D2D_POINT_2F { x, y },
                        });
                    }
                }
                PathCmd::ArcTo {
                    rx,
                    ry,
                    rot,
                    large_arc,
                    sweep,
                    x,
                    y,
                } => {
                    if figure_open {
                        if rx <= 1e-4 || ry <= 1e-4 {
                            sink.AddLine(D2D_POINT_2F { x, y });
                        } else {
                            sink.AddArc(&D2D1_ARC_SEGMENT {
                                point: D2D_POINT_2F { x, y },
                                size: D2D_SIZE_F {
                                    width: rx,
                                    height: ry,
                                },
                                rotationAngle: rot,
                                sweepDirection: if sweep {
                                    D2D1_SWEEP_DIRECTION_CLOCKWISE
                                } else {
                                    D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                                },
                                arcSize: if large_arc {
                                    D2D1_ARC_SIZE_LARGE
                                } else {
                                    D2D1_ARC_SIZE_SMALL
                                },
                            });
                        }
                    }
                }
                PathCmd::Close => {
                    if figure_open {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        figure_open = false;
                    }
                }
            }
        }
        if figure_open {
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
        }
    }
}

fn emit_circle_stroke(sink: &ID2D1GeometrySink, cx: f32, cy: f32, r: f32) {
    if r <= 1e-4 {
        return;
    }
    unsafe {
        sink.BeginFigure(D2D_POINT_2F { x: cx - r, y: cy }, D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: D2D_POINT_2F { x: cx + r, y: cy },
            size: D2D_SIZE_F {
                width: r,
                height: r,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: D2D_POINT_2F { x: cx - r, y: cy },
            size: D2D_SIZE_F {
                width: r,
                height: r,
            },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    }
}

fn emit_rounded_rect_stroke(sink: &ID2D1GeometrySink, x: f32, y: f32, w: f32, h: f32, rx: f32) {
    let r = rx.clamp(0.0, (w * 0.5).min(h * 0.5));
    let x1 = x + w;
    let y1 = y + h;
    unsafe {
        sink.BeginFigure(D2D_POINT_2F { x: x + r, y }, D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddLine(D2D_POINT_2F { x: x1 - r, y });
        if r > 1e-3 {
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: x1, y: y + r },
                size: D2D_SIZE_F {
                    width: r,
                    height: r,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        }
        sink.AddLine(D2D_POINT_2F { x: x1, y: y1 - r });
        if r > 1e-3 {
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: x1 - r, y: y1 },
                size: D2D_SIZE_F {
                    width: r,
                    height: r,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        }
        sink.AddLine(D2D_POINT_2F { x: x + r, y: y1 });
        if r > 1e-3 {
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x, y: y1 - r },
                size: D2D_SIZE_F {
                    width: r,
                    height: r,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        }
        sink.AddLine(D2D_POINT_2F { x, y: y + r });
        if r > 1e-3 {
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: x + r, y },
                size: D2D_SIZE_F {
                    width: r,
                    height: r,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
    }
}

/// Renders a cached 24x24 `LucideIcon` scaled precisely into `rect` with round caps/joins.
/// `stroke_width` is specified in 24px design units (e.g. `1.75` or `1.9`).
pub fn draw_lucide_icon(
    ctx: &ID2D1DeviceContext,
    gpu: &SharedGraphicsDevice,
    brush: &ID2D1SolidColorBrush,
    icon: LucideIcon,
    rect: RectF,
    color: Rgba,
    stroke_width: f32,
) {
    let Some(cached) = gpu.icon_cache.get(icon) else {
        return;
    };
    let size = rect.width.min(rect.height);
    if size <= 1.0 {
        return;
    }
    let scale = size / 24.0;
    let ox = rect.x + (rect.width - size) * 0.5;
    let oy = rect.y + (rect.height - size) * 0.5;
    let local = Matrix3x2 {
        M11: scale,
        M12: 0.0,
        M21: 0.0,
        M22: scale,
        M31: ox,
        M32: oy,
    };

    unsafe {
        let mut prev = Matrix3x2::identity();
        ctx.GetTransform(&mut prev);
        // Compose local icon transform with any active parent translation (e.g. TopPill slide).
        let combined = Matrix3x2 {
            M11: local.M11 * prev.M11 + local.M12 * prev.M21,
            M12: local.M11 * prev.M12 + local.M12 * prev.M22,
            M21: local.M21 * prev.M11 + local.M22 * prev.M21,
            M22: local.M21 * prev.M12 + local.M22 * prev.M22,
            M31: local.M31 * prev.M11 + local.M32 * prev.M21 + prev.M31,
            M32: local.M31 * prev.M12 + local.M32 * prev.M22 + prev.M32,
        };
        ctx.SetTransform(&combined);
        brush.SetColor(&color.to_d2d());
        ctx.DrawGeometry(
            &cached.stroke_geom,
            brush,
            stroke_width.clamp(1.2, 2.8),
            &gpu.round_stroke,
        );
        for &(cx, cy, r) in &cached.filled_dots {
            ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: r,
                    radiusY: r,
                },
                brush,
            );
        }
        ctx.SetTransform(&prev);
    }
}

/// Convenience helper for drawing a centered square `LucideIcon` at `(cx, cy)`.
#[allow(clippy::too_many_arguments)]
pub fn draw_lucide_centered(
    ctx: &ID2D1DeviceContext,
    gpu: &SharedGraphicsDevice,
    brush: &ID2D1SolidColorBrush,
    icon: LucideIcon,
    cx: f32,
    cy: f32,
    size: f32,
    color: Rgba,
) {
    let rect = RectF {
        x: cx - size * 0.5,
        y: cy - size * 0.5,
        width: size,
        height: size,
    };
    draw_lucide_icon(ctx, gpu, brush, icon, rect, color, 1.85);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_in_viewbox(icon: LucideIcon, x: f32, y: f32) {
        assert!(
            (-0.5..=24.5).contains(&x) && (-0.5..=24.5).contains(&y),
            "{icon:?} coordinate ({x}, {y}) out of 24x24 viewBox"
        );
    }

    #[test]
    fn all_lucide_icons_parse_cleanly_within_24x24_bounds() {
        assert_eq!(LucideIcon::ALL.len(), 57);
        for (idx, &icon) in LucideIcon::ALL.iter().enumerate() {
            assert_eq!(
                icon as usize, idx,
                "enum discriminant mismatch for {icon:?}"
            );
            let prims = icon_primitives(icon);
            assert!(!prims.is_empty(), "{icon:?} has no primitives");

            let mut total_ops = 0usize;
            for prim in prims {
                match *prim {
                    SvgPrimitive::Path(d) => {
                        let cmds = parse_svg_path_commands(d)
                            .unwrap_or_else(|e| panic!("{icon:?} failed to parse '{d}': {e}"));
                        assert!(!cmds.is_empty(), "{icon:?} produced empty path for '{d}'");
                        for cmd in &cmds {
                            match *cmd {
                                PathCmd::MoveTo(x, y) | PathCmd::LineTo(x, y) => {
                                    assert_in_viewbox(icon, x, y);
                                }
                                PathCmd::CubicTo { x, y, .. } | PathCmd::QuadTo { x, y, .. } => {
                                    assert_in_viewbox(icon, x, y);
                                }
                                PathCmd::ArcTo { rx, ry, x, y, .. } => {
                                    assert!(rx.is_finite() && ry.is_finite());
                                    assert_in_viewbox(icon, x, y);
                                }
                                PathCmd::Close => {}
                            }
                        }
                        total_ops += cmds.len();
                    }
                    SvgPrimitive::Circle { cx, cy, r, .. } => {
                        assert!(r > 0.0 && r <= 12.0, "{icon:?} invalid circle radius {r}");
                        assert_in_viewbox(icon, cx - r, cy - r);
                        assert_in_viewbox(icon, cx + r, cy + r);
                        total_ops += 1;
                    }
                    SvgPrimitive::Line { x1, y1, x2, y2 } => {
                        assert_in_viewbox(icon, x1, y1);
                        assert_in_viewbox(icon, x2, y2);
                        total_ops += 1;
                    }
                    SvgPrimitive::Rect { x, y, w, h, rx } => {
                        assert!(w > 0.0 && h > 0.0 && rx >= 0.0);
                        assert_in_viewbox(icon, x, y);
                        assert_in_viewbox(icon, x + w, y + h);
                        total_ops += 1;
                    }
                    SvgPrimitive::Polyline(pts) => {
                        assert!(pts.len() >= 2);
                        for &(px, py) in pts {
                            assert_in_viewbox(icon, px, py);
                        }
                        total_ops += pts.len();
                    }
                }
            }
            assert!(total_ops > 0, "{icon:?} emitted zero operations");
        }
    }

    #[test]
    fn svg_parser_supports_all_required_commands_and_arc_flags() {
        let cmds = parse_svg_path_commands(
            "M2 3 l4 5 H12 v6 C12 16 14 18 16 18 S20 14 20 12 Q20 8 16 8 A4 4 0 0 1 12 4 Z",
        )
        .expect("full command suite should parse");
        assert!(cmds.iter().any(|c| matches!(c, PathCmd::MoveTo(2.0, 3.0))));
        assert!(cmds.iter().any(|c| matches!(c, PathCmd::LineTo(6.0, 8.0))));
        assert!(cmds.iter().any(|c| matches!(c, PathCmd::LineTo(12.0, 8.0))));
        assert!(cmds
            .iter()
            .any(|c| matches!(c, PathCmd::LineTo(12.0, 14.0))));
        assert!(cmds.iter().any(|c| matches!(
            c,
            PathCmd::CubicTo {
                x: 16.0,
                y: 18.0,
                ..
            }
        )));
        assert!(cmds.iter().any(|c| matches!(
            c,
            PathCmd::CubicTo {
                x: 20.0,
                y: 12.0,
                ..
            }
        )));
        assert!(cmds.iter().any(|c| matches!(
            c,
            PathCmd::QuadTo {
                x: 16.0,
                y: 8.0,
                ..
            }
        )));
        assert!(cmds.iter().any(|c| matches!(
            c,
            PathCmd::ArcTo {
                rx: 4.0,
                ry: 4.0,
                large_arc: false,
                sweep: true,
                x: 12.0,
                y: 4.0,
                ..
            }
        )));
        assert!(cmds.iter().any(|c| matches!(c, PathCmd::Close)));
    }
}
