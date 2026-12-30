use proptest::prelude::*;
use ui_gpui::draw::crt::scanlines;

proptest! {
    /// どの拡大率でも、線は物理ピクセルにそろい、同じ間隔で画面を覆う。
    #[test]
    fn lines_sit_on_whole_pixels(height in 1f32..3000., scale in prop::sample::select(vec![1f32, 1.25, 1.5, 1.75, 2., 3.])) {
        let lines: Vec<_> = scanlines(height, scale).collect();
        let is_whole = |v: f32| (v * scale - (v * scale).round()).abs() < 0.01;
        prop_assert!(lines.iter().all(|(y, thickness)| is_whole(*y) && is_whole(*thickness)));
        let (_, thickness) = lines[0];
        prop_assert!(lines.windows(2).all(|w| (w[1].0 - w[0].0 - thickness * 3.).abs() < 0.01));
        let last = lines[lines.len() - 1].0;
        prop_assert!(last < height && last + thickness * 3. >= height - 0.01);
    }
}
