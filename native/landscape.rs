/// Static alpine silhouettes. Coordinates are normalized to the window width.
fn draw_landscape(canvas: &mut Canvas, look: Look) {
    let height = (BEACH * look.scale).round();
    canvas.begin(look.width as u32, height as u32);
    let colors = strip::colors(look.theme);
    canvas.fill(&Rect::new(0.0, 0.0, look.width, height), colors.front);
    let fit = Affine::scale_non_uniform(look.width / 1000.0, height / 150.0);
    let ink = if look.theme == Theme::Light {
        Color::from_rgb8(0x23, 0x60, 0x67)
    } else {
        Color::from_rgb8(0x76, 0xcb, 0xbe)
    };
    for (path, opacity) in [
        ("M0 46L86 18L194 63L312 42L431 93L620 62L696 78L842 4L917 47L1000 12V150H0Z", 0.12),
        ("M0 60L140 85L192 72L315 103L518 86L674 100L847 58L912 67L1000 46V150H0Z", 0.20),
        ("M0 74L100 93L246 109L358 139L606 143L715 119L922 96L1000 64V150H0Z", 0.32),
    ] {
        canvas.fill(&(fit * outline(path)), ink.with_alpha(opacity));
    }
}
