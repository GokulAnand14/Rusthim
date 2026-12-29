//! Rusthim: Real-time GPU-accelerated Manim engine in Rust.

pub use rusthim_anim as anim;
pub use rusthim_core as core;
pub use rusthim_plot as plot;
pub use rusthim_render as render;
pub use rusthim_script as script;
pub use rusthim_text as text;

pub mod prelude {
    pub use glam::{DVec3, dvec3};
    pub use rusthim_anim::{
        AnimateValue, Animation, AnimationGroup, CameraMove, Create, FadeIn, FadeOut, Flash,
        Circumscribe, GrowFromCenter, Indicate, MHandle, MeshFadeIn, MeshRotate, MeshTransform,
        MoveTo, Rotate, Scale, Scene, Shift, Transform, Uncreate, VHandle, Write,
    };
    pub use rusthim_core::{
        Annulus, Arc, Arrow, Arrow3D, BG_DARK, BLACK, BLUE, BLUE_A, BLUE_B, BLUE_C, BLUE_D,
        BLUE_E, BackgroundRectangle, BezierPath, Brace, Camera, Circle, Color, Cone, Cross, Cube,
        CubicBezier, Cylinder, DARK_BROWN, DARK_GRAY, DARKER_GRAY, DL, DOWN, DR, DashedLine, Dot,
        DoubleArrow, GOLD, GOLD_A, GOLD_B, GOLD_C, GOLD_D, GOLD_E, GRAY, GRAY_A, GRAY_B, GRAY_C,
        GRAY_D, GRAY_E, GREEN, GREEN_A, GREEN_B, GREEN_C, GREEN_D, GREEN_E, IN, LEFT, LIGHT_BROWN,
        LIGHT_GRAY, LIGHT_PINK, Line, Line3D, MAROON, MAROON_A, MAROON_B, MAROON_C, MAROON_D,
        MAROON_E, Mesh3D, ORIGIN, ORANGE, OUT, PINK, PURPLE, PURPLE_A, PURPLE_B, PURPLE_C,
        PURPLE_D, PURPLE_E, PathBuilder, Polygon, Prism, RED, RED_A, RED_B, RED_C, RED_D, RED_E,
        RIGHT, RateFunc, Rectangle, RegularPolygon, RoundedRectangle, Sector, Sphere, Square,
        Star, Subpath, Surface3D, SurroundingRectangle, TEAL, TEAL_A, TEAL_B, TEAL_C, TEAL_D,
        TEAL_E, TRANSPARENT, Torus, Triangle, UL, UP, UR, Underline, VGroup, VMobject,
        ValueTracker, Vector, WHITE, YELLOW, YELLOW_A, YELLOW_B, YELLOW_C, YELLOW_D, YELLOW_E,
    };
    pub use rusthim_plot::{
        Axes, DecimalNumber, NumberLine, NumberPlane, ThreeDAxes, TracedPath,
        highlight_dot_on_curve,
    };
    pub use rusthim_text::{MathTex, SVGMobject, Tex, Text, TextStyle};
}
