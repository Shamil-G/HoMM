//! Гексы боевого поля. Смещённые координаты, нечётные ряды сдвинуты вправо (odd-r).

pub const WIDTH: i32 = 15;
pub const HEIGHT: i32 = 11;
/// Число клеток поля: размер плоских массивов, индексируемых через `Hex::index`.
pub const CELLS: usize = (WIDTH * HEIGHT) as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hex {
    pub col: i32,
    pub row: i32,
}

impl Hex {
    pub const fn new(col: i32, row: i32) -> Self {
        Self { col, row }
    }

    pub fn in_bounds(self) -> bool {
        (0..WIDTH).contains(&self.col) && (0..HEIGHT).contains(&self.row)
    }

    /// Центр гекса при радиусе 1 в экранных осях (x вправо, y вниз).
    pub fn xy(self) -> (f32, f32) {
        (
            3f32.sqrt() * (self.col as f32 + 0.5 * (self.row & 1) as f32),
            1.5 * self.row as f32,
        )
    }

    /// Ближайшее из шести направлений от этого гекса к `other`. Номера совпадают с порядком
    /// `neighbors()`: 0 — вправо, далее против часовой стрелки: 1 — вверх-вправо, 2 — вверх-влево,
    /// 3 — влево, 4 — вниз-влево, 5 — вниз-вправо. Для далёких гексов это грань, обращённая к `other`.
    pub fn direction_to(self, other: Hex) -> usize {
        let (x1, y1) = self.xy();
        let (x2, y2) = other.xy();
        let angle = (y1 - y2).atan2(x2 - x1);
        ((angle / (std::f32::consts::PI / 3.0)).round() as i32).rem_euclid(6) as usize
    }

    /// Номер клетки в плоском массиве. Только для гексов внутри поля.
    pub fn index(self) -> usize {
        debug_assert!(self.in_bounds());
        (self.row * WIDTH + self.col) as usize
    }

    fn axial(self) -> (i32, i32) {
        (self.col - (self.row - (self.row & 1)) / 2, self.row)
    }

    pub fn distance(self, other: Hex) -> i32 {
        let (q1, r1) = self.axial();
        let (q2, r2) = other.axial();
        let dq = q1 - q2;
        let dr = r1 - r2;
        (dq.abs() + dr.abs() + (dq + dr).abs()) / 2
    }

    /// Гекс по осевым координатам (обратное к `axial`).
    fn from_axial(q: i32, r: i32) -> Hex {
        Hex::new(q + (r - (r & 1)) / 2, r)
    }

    /// Гексы на прямой от этого гекса к `other`, без самих концов. Для соседних гексов пусто.
    pub fn between(self, other: Hex) -> Vec<Hex> {
        let n = self.distance(other);
        let ((q1, r1), (q2, r2)) = (self.axial(), other.axial());
        // кубические координаты (x = q, z = r, y = -x - z) с небольшим сдвигом против попадания на ребро
        let (fx1, fz1) = (q1 as f32 + 1e-3, r1 as f32 + 1e-3);
        let (fx2, fz2) = (q2 as f32 + 1e-3, r2 as f32 + 1e-3);
        (1..n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let (x, z) = (fx1 + (fx2 - fx1) * t, fz1 + (fz2 - fz1) * t);
                let y = -x - z;
                let (mut rx, mut ry, mut rz) = (x.round(), y.round(), z.round());
                let (dx, dy, dz) = ((rx - x).abs(), (ry - y).abs(), (rz - z).abs());
                if dx > dy && dx > dz {
                    rx = -ry - rz;
                } else if dy > dz {
                    ry = -rx - rz;
                } else {
                    rz = -rx - ry;
                }
                let _ = ry;
                Hex::from_axial(rx as i32, rz as i32)
            })
            .collect()
    }

    /// Шесть соседей (могут лежать за границей поля, см. `in_bounds`).
    pub fn neighbors(self) -> [Hex; 6] {
        let d: [(i32, i32); 6] = if self.row & 1 == 0 {
            [(1, 0), (0, -1), (-1, -1), (-1, 0), (-1, 1), (0, 1)]
        } else {
            [(1, 0), (1, -1), (0, -1), (-1, 0), (0, 1), (1, 1)]
        };
        d.map(|(dc, dr)| Hex::new(self.col + dc, self.row + dr))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_cells() -> impl Iterator<Item = Hex> {
        (0..HEIGHT).flat_map(|row| (0..WIDTH).map(move |col| Hex::new(col, row)))
    }

    #[test]
    fn neighbors_are_at_distance_one() {
        for h in all_cells() {
            for n in h.neighbors() {
                assert_eq!(h.distance(n), 1, "{h:?} -> {n:?}");
            }
        }
    }

    #[test]
    fn direction_to_matches_neighbor_order() {
        for h in all_cells() {
            for (k, n) in h.neighbors().into_iter().enumerate() {
                assert_eq!(h.direction_to(n), k, "{h:?} -> {n:?}");
            }
        }
    }

    #[test]
    fn direction_to_far_hexes() {
        let h = Hex::new(7, 5);
        assert_eq!(h.direction_to(Hex::new(14, 5)), 0); // вправо
        assert_eq!(h.direction_to(Hex::new(0, 5)), 3); // влево
        assert_eq!(h.direction_to(Hex::new(9, 7)), 5); // вниз-вправо
        assert_eq!(h.direction_to(Hex::new(5, 3)), 2); // вверх-влево
    }

    #[test]
    fn neighbors_are_mutual() {
        for h in all_cells() {
            for n in h.neighbors() {
                assert!(n.neighbors().contains(&h), "{h:?} <-> {n:?}");
            }
        }
    }

    #[test]
    fn distance_is_symmetric_and_zero_on_self() {
        let a = Hex::new(3, 2);
        let b = Hex::new(11, 9);
        assert_eq!(a.distance(b), b.distance(a));
        assert_eq!(a.distance(a), 0);
    }

    #[test]
    fn distance_along_a_row() {
        assert_eq!(Hex::new(0, 0).distance(Hex::new(14, 0)), 14);
    }

    #[test]
    fn index_is_unique_and_covers_the_field() {
        let mut seen = [false; CELLS];
        for h in all_cells() {
            assert!(!seen[h.index()], "{h:?}");
            seen[h.index()] = true;
        }
        assert!(seen.iter().all(|&s| s));
    }

    #[test]
    fn bounds() {
        assert!(Hex::new(0, 0).in_bounds());
        assert!(Hex::new(WIDTH - 1, HEIGHT - 1).in_bounds());
        assert!(!Hex::new(-1, 0).in_bounds());
        assert!(!Hex::new(WIDTH, 0).in_bounds());
        assert!(!Hex::new(0, HEIGHT).in_bounds());
    }

    #[test]
    fn between_lists_the_hexes_on_the_line() {
        let (a, b) = (Hex::new(2, 5), Hex::new(8, 5));
        assert_eq!(a.between(b), (3..8).map(|c| Hex::new(c, 5)).collect::<Vec<_>>());
        assert!(a.between(a.neighbors()[0]).is_empty());
        assert!(a.between(a).is_empty());
    }

    #[test]
    fn between_has_distance_minus_one_hexes_each_one_step_apart() {
        for (a, b) in [(Hex::new(0, 0), Hex::new(7, 6)), (Hex::new(3, 9), Hex::new(11, 2)), (Hex::new(1, 4), Hex::new(13, 5)), (Hex::new(5, 1), Hex::new(5, 8))] {
            let line = a.between(b);
            assert_eq!(line.len() as i32, a.distance(b) - 1, "{a:?} -> {b:?}");
            let mut chain = vec![a];
            chain.extend(line);
            chain.push(b);
            assert!(chain.windows(2).all(|w| w[0].distance(w[1]) == 1), "цепочка разорвана: {chain:?}");
        }
    }
}
