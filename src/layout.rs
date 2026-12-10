//! Раскладка гексов на экране: гекс боевого поля → пиксели.
//! Гексы «острым углом вверх», нечётные ряды сдвинуты вправо (как в `battle::hex`).

use homm::battle::hex::{Hex, HEIGHT, WIDTH};

/// Центр гекса относительно центра гекса (0, 0). `size` — радиус гекса в пикселях.
pub fn hex_to_pixel(h: Hex, size: f32) -> (f32, f32) {
    let (x, y) = h.xy();
    (x * size, y * size)
}

/// Гекс под точкой, заданной в тех же координатах, что и `hex_to_pixel`.
/// `None`, если точка за пределами поля.
pub fn pixel_to_hex(x: f32, y: f32, size: f32) -> Option<Hex> {
    let (hex, dist) = (0..HEIGHT)
        .flat_map(|row| (0..WIDTH).map(move |col| Hex::new(col, row)))
        .map(|h| {
            let (cx, cy) = hex_to_pixel(h, size);
            (h, ((x - cx).powi(2) + (y - cy).powi(2)).sqrt())
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    (dist <= size).then_some(hex)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_to_hex_round_trip() {
        let size = 30.0;
        for row in 0..HEIGHT {
            for col in 0..WIDTH {
                let h = Hex::new(col, row);
                let (x, y) = hex_to_pixel(h, size);
                assert_eq!(pixel_to_hex(x, y, size), Some(h));
                // точка внутри того же гекса, но не в центре
                assert_eq!(pixel_to_hex(x + 0.3 * size, y + 0.2 * size, size), Some(h));
            }
        }
    }

    #[test]
    fn pixel_outside_board_is_none() {
        assert_eq!(pixel_to_hex(-500.0, -500.0, 30.0), None);
        assert_eq!(pixel_to_hex(5000.0, 100.0, 30.0), None);
    }

    #[test]
    fn neighbors_are_drawn_edge_to_edge() {
        // Если раскладка согласована с Hex::neighbors, то расстояние между
        // центрами соседних гексов на экране всегда равно √3·size.
        let size = 30.0;
        let step = size * 3f32.sqrt();
        for row in 0..HEIGHT {
            for col in 0..WIDTH {
                let h = Hex::new(col, row);
                let (x, y) = hex_to_pixel(h, size);
                for n in h.neighbors().into_iter().filter(|n| n.in_bounds()) {
                    let (nx, ny) = hex_to_pixel(n, size);
                    let d = ((x - nx).powi(2) + (y - ny).powi(2)).sqrt();
                    assert!((d - step).abs() < 1e-3, "{h:?} -> {n:?}: {d} вместо {step}");
                }
            }
        }
    }
}
