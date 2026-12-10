//! Печать сгенерированной карты приключений в текстовом виде.
//! Запуск: cargo run --release --bin map [seed] [ширина] [высота]

use homm::adventure::{Map, Object, Terrain};

fn main() {
    let arg = |i: usize, default: u64| {
        std::env::args().nth(i).and_then(|a| a.parse().ok()).unwrap_or(default)
    };
    let map = Map::generate(arg(1, 1), arg(2, 48) as usize, arg(3, 48) as usize);
    for y in 0..map.height {
        let row: String = (0..map.width)
            .map(|x| match (map.object((x, y)), map.terrain((x, y))) {
                _ if (x, y) == map.start => '@',
                (Some(Object::Monster { tier, .. }), _) => char::from(b'0' + tier),
                (Some(Object::Resource { .. }), _) => '$',
                (None, Terrain::Grass) => '.',
                (None, Terrain::Forest) => 'f',
                (None, Terrain::Water) => '~',
                (None, Terrain::Rock) => '#',
            })
            .collect();
        println!("{row}");
    }
}
