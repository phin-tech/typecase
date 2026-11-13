//! Draws a formula and a diagram to PNGs in the folder given, with resvg as GPUI does, to look at them.

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).expect("a folder to write to"));
    let tex =
        r"\int_0^1 x^2\,dx = \frac{1}{3},\quad \sum_{n=1}^{\infty} \frac{1}{n^2} = \frac{\pi^2}{6}";
    let math = typecase_rich::math(tex, true, 24., "#e6e6e6").unwrap();
    let colors = typecase_rich::Colors::new("#e6e6e6", "#2a2d33", "#5b6270", true);
    let source = "flowchart TD\n  A[Agent answers] --> B{Has math?}\n  B -->|yes| C[KaTeX]\n  B -->|no| D[Text]\n  C --> E[Panel]\n  D --> E";
    let diagram = typecase_rich::mermaid(source, 14., &colors).unwrap();
    for (name, drawing) in [("math", math), ("diagram", diagram)] {
        let tree = resvg::usvg::Tree::from_data(&drawing.svg, &Default::default()).unwrap();
        let size = tree.size().to_int_size().scale_by(2.).unwrap();
        let mut pixmap = resvg::tiny_skia::Pixmap::new(size.width(), size.height()).unwrap();
        pixmap.fill(resvg::tiny_skia::Color::from_rgba8(30, 31, 34, 255));
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(2., 2.),
            &mut pixmap.as_mut(),
        );
        pixmap.save_png(out.join(format!("{name}.png"))).unwrap();
    }
}
