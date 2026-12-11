//! Схематичное окно боя. По умолчанию игрок ходит синими (мышью), ИИ красными.
//! Игрок: клик по клетке — идти, клик по врагу — атаковать, Space — пропустить ход.
//! Общие: H — играть самому / смотреть ИИ против ИИ, R — новый бой, Esc — выход.
//! ИИ против ИИ: Space — пауза/пуск, →/N — один ход, ↑/↓ — скорость.
//! Скриншот для проверки: cargo run --release -- --screenshot out.png [ходов] [--hover колонка ряд]

mod fx;
mod gfx3d;
mod layout;
mod mapview;
mod models3d;
mod player;
mod scenery;
mod skinned;
mod view3d;

use homm::battle::damage::{expected_damage, expected_shot_damage};
use homm::battle::hex::{Hex, HEIGHT, WIDTH};
use homm::battle::difficulty::{self, Level, LEVELS};
use homm::battle::records::Records;
use homm::battle::scenarios;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use homm::battle::unit::{Side, Stack, UnitType};
use homm::battle::{ai, Action, Battle, Notice, Outcome};
use macroquad::prelude::*;
use scenery::{DecalKind, ObstacleKind};

const HEX_SIZE: f32 = 30.0;
/// Логические размеры сцены: поле слева, панель армий справа. Окно любого размера показывает их
/// с масштабом `fit_scale` (векторная графика и текст остаются чёткими).
const L_W: f32 = 1240.0;
const L_H: f32 = 700.0;
static SCALE_BITS: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0
const ORIGIN: Vec2 = vec2(70.0, 130.0);
const FLOAT_LIFETIME: f32 = 1.5;
/// Возраст эффекта, у которого его нет (ещё не начался или давно закончился).
const IDLE: f32 = 99.0;
/// Уровень сложности по умолчанию: Average.
const DEFAULT_LEVEL: usize = 2;
/// Ключ сценария окна в файле рекордов.
const SCENARIO: &str = "skirmish-v3"; // v3: Champion и Seraph занимают два гекса, рекорды v2 не подходят

/// Файл рекордов: в папке данных приложения (`%APPDATA%\HoMM`), иначе рядом с программой.
fn records_path() -> std::path::PathBuf {
    match std::env::var_os("APPDATA") {
        Some(dir) => std::path::PathBuf::from(dir).join("HoMM").join("records.txt"),
        None => std::path::PathBuf::from("records.txt"),
    }
}
/// Сколько боёв решатель играет за игрока, чтобы оценить оптимум (в фоне, около 0,5 с на бой).
const OPTIMUM_SEEDS: u64 = 16;

/// Сложность: выбранный уровень и оптимум игрока (считается решателем в фоновом потоке).
struct Difficulty {
    level: usize,
    optimum: Option<f64>,
    rx: Option<Receiver<f64>>,
}

impl Difficulty {
    fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // один поток: игра не должна занимать все ядра и разгонять вентилятор
            let _ = tx.send(difficulty::optimum_parallel(&scenarios::skirmish, Side::Attacker, 0..OPTIMUM_SEEDS, 1));
        });
        Difficulty { level: DEFAULT_LEVEL, optimum: None, rx: Some(rx) }
    }

    /// Без расчёта: на карте приключений оптимум скирмиша не нужен, процессор не занимаем.
    fn idle() -> Self {
        Difficulty { level: DEFAULT_LEVEL, optimum: None, rx: None }
    }

    /// Без фонового потока: оптимум считается сразу (для скриншотов).
    fn computed_now(seeds: u64) -> Self {
        let optimum = difficulty::optimum_parallel(&scenarios::skirmish, Side::Attacker, 0..seeds, difficulty::default_threads());
        Difficulty { level: DEFAULT_LEVEL, optimum: Some(optimum), rx: None }
    }

    fn poll(&mut self) {
        if let Some(value) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.optimum = Some(value);
            self.rx = None;
        }
    }

    fn level(&self) -> Level {
        LEVELS[self.level]
    }

    fn next_level(&mut self) {
        self.level = (self.level + 1) % LEVELS.len();
    }

    /// Допустимые потери игрока, когда оптимум уже посчитан.
    fn limit(&self, battle: &Battle) -> Option<f64> {
        let floor = cheapest_player_unit(battle);
        self.optimum.map(|o| difficulty::loss_limit(o, floor, self.level()))
    }

    /// Самый трудный уровень, на котором бой засчитан (после победы).
    fn achieved(&self, battle: &Battle) -> Option<usize> {
        let floor = cheapest_player_unit(battle);
        self.optimum.and_then(|o| difficulty::achieved_level(battle, Side::Attacker, o, floor))
    }

}

/// Цена самого дешёвого существа в армии игрока (нижняя граница допуска потерь).
fn cheapest_player_unit(battle: &Battle) -> f64 {
    let cost = battle.stacks.iter().filter(|s| s.side == Side::Attacker).map(|s| s.kind.cost).min();
    f64::from(cost.unwrap_or(1))
}

/// Текст и цвет итога боя: на каком уровне пройден (самый трудный из выполненных).
fn achievement_text(achieved: Option<usize>, chosen: usize, optimum_known: bool, new_best: bool) -> (String, Color) {
    if !optimum_known {
        return ("Computing the optimum...".to_owned(), GRAY);
    }
    let (text, color) = match achieved {
        None => ("Battle not won".to_owned(), Color::new(1.0, 0.45, 0.4, 1.0)),
        Some(i) if i <= chosen => (
            format!("PASSED AT LEVEL: {}", LEVELS[i].name.to_uppercase()),
            if i < chosen { YELLOW } else { Color::new(0.5, 0.95, 0.5, 1.0) },
        ),
        Some(i) => (
            format!("{} not met, passed at {}", LEVELS[chosen].name, LEVELS[i].name),
            Color::new(1.0, 0.75, 0.3, 1.0),
        ),
    };
    if new_best {
        (format!("{text}   NEW BEST!"), YELLOW)
    } else {
        (text, color)
    }
}

struct Floating {
    pos: Vec2,
    text: String,
    age: f32,
}

/// Летящая стрела; показывается, пока виден стрелок.
struct Arrow {
    owner: usize,
    from: Vec2,
    to: Vec2,
    age: f32,
}

/// Искра при попадании; показывается, пока виден пострадавший отряд.
struct Spark {
    owner: usize,
    origin: Vec2,
    angle: f32,
    speed: f32,
    age: f32,
}

struct App {
    battle: Battle,
    seed: u64,
    /// Где сейчас нарисован каждый отряд (плавно догоняет свой гекс).
    shown: Vec<Vec2>,
    floats: Vec<Floating>,
    /// Возраст эффектов по отрядам (отрицательный — ещё ждёт своей очереди): дрожь от попадания,
    /// рывок при ударе (с направлением), исчезновение погибшего.
    hit: Vec<f32>,
    lunge: Vec<(f32, Vec2)>,
    fade: Vec<f32>,
    arrows: Vec<Arrow>,
    sparks: Vec<Spark>,
    message: String,
    /// Игрок сам ходит синими. Иначе ИИ играет за обе стороны.
    human: bool,
    /// Игрок уже сделал ход: уровень сложности менять нельзя.
    moved: bool,
    /// Расстановка: бой ещё не начат, игрок двигает свои отряды в синей зоне.
    placing: bool,
    /// Выбранный при расстановке отряд.
    selected: Option<usize>,
    /// Исходная расстановка (по ней пересобирается бой) и препятствия.
    plan: Vec<Stack>,
    obstacles: Vec<Hex>,
    /// Результат боя уже занесён в рекорды.
    recorded: bool,
    /// В этом бою побит рекорд уровня.
    new_best: bool,
    /// Пауза ИИ против ИИ (в режиме игрока не используется).
    paused: bool,
    speed: f32,
    timer: f32,
    /// Для скриншотов: считать, что мышь над этим гексом.
    hover_override: Option<Hex>,
    /// Бой героя с карты приключений: рекорды и уровни сложности не действуют.
    encounter: bool,
    /// Трёхмерный вид поля (V переключает на плоский).
    view3d: bool,
}

/// Середина отряда: у крупного — между головой и хвостом.
fn stack_center(s: &Stack) -> Vec2 {
    let cells: Vec<Vec2> = s.cells().map(center).collect();
    cells.iter().sum::<Vec2>() / cells.len() as f32
}

fn center(h: Hex) -> Vec2 {
    let (x, y) = layout::hex_to_pixel(h, HEX_SIZE);
    ORIGIN + vec2(x, y)
}

fn side_color(side: Side) -> Color {
    match side {
        Side::Attacker => Color::new(0.25, 0.55, 0.95, 1.0),
        Side::Defender => Color::new(0.90, 0.35, 0.32, 1.0),
    }
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Attacker => "Blue",
        Side::Defender => "Red",
    }
}

const PLACE_MESSAGE: &str = "Place your army: click a unit (the ambush too), then a blue hex. Enter: start the battle";

fn start_message(human: bool) -> &'static str {
    if human {
        "Your move, Blue"
    } else {
        "AI vs AI: press Space to start"
    }
}

impl App {
    fn new(seed: u64) -> Self {
        let (plan, obstacles) = scenarios::skirmish_plan(seed);
        Self::with_plan(seed, plan, obstacles)
    }

    /// Бой армии героя с нейтральным отрядом.
    fn encounter(seed: u64, army: &[(UnitType, u32)], foe: UnitType, count: u32) -> Self {
        let (plan, obstacles) = scenarios::encounter_plan(seed, army, foe, count);
        let message = "Place your army: click a unit, then a blue hex. Enter: start the battle".to_owned();
        App { encounter: true, message, ..Self::with_plan(seed, plan, obstacles) }
    }

    fn with_plan(seed: u64, plan: Vec<Stack>, obstacles: Vec<Hex>) -> Self {
        let battle = Battle::with_obstacles(plan.clone(), &obstacles, seed);
        let shown = battle.stacks.iter().map(stack_center).collect();
        let n = battle.stacks.len();
        App {
            battle,
            seed,
            shown,
            floats: Vec::new(),
            hit: vec![IDLE; n],
            lunge: vec![(IDLE, Vec2::ZERO); n],
            fade: vec![IDLE; n],
            arrows: Vec::new(),
            sparks: Vec::new(),
            message: PLACE_MESSAGE.to_owned(),
            human: true,
            moved: false,
            placing: true,
            selected: None,
            plan,
            obstacles,
            recorded: false,
            new_best: false,
            paused: true,
            speed: 1.0,
            timer: 0.0,
            hover_override: None,
            encounter: false,
            view3d: true,
        }
    }

    /// Чьими глазами смотрим: в режиме игрока — синих, в наблюдении за ИИ видно всё.
    fn viewer(&self) -> Option<Side> {
        self.human.then_some(Side::Attacker)
    }

    /// Нарисован ли отряд на поле (чужая засада не видна).
    fn seen(&self, i: usize) -> bool {
        self.viewer().is_none_or(|v| self.battle.is_visible_to(v, i))
    }

    /// Отряд игрока, если сейчас его ход.
    fn player_turn(&self) -> Option<usize> {
        if self.placing {
            return None;
        }
        let actor = self.battle.current()?;
        (self.human && self.battle.stacks[actor].side == Side::Attacker).then_some(actor)
    }

    fn hovered(&self) -> Option<Hex> {
        if self.hover_override.is_some() {
            return self.hover_override;
        }
        if self.view3d {
            return view3d::hex_under_mouse();
        }
        let m = mouse_logical();
        layout::pixel_to_hex(m.x - ORIGIN.x, m.y - ORIGIN.y, HEX_SIZE)
    }

    /// Что сделает клик по гексу под мышью (только в ход игрока).
    fn preview(&self) -> Option<Action> {
        let actor = self.player_turn()?;
        let hovered = self.hovered()?;
        if self.view3d {
            // в трёхмерном виде гекс для подхода выбирается по точке земли под мышью (единицы гекса)
            let ground = match self.hover_override {
                Some(h) => vec2(h.xy().0, h.xy().1),
                None => view3d::mouse_ground().unwrap_or(Vec2::ZERO),
            };
            return player::click_action(&self.battle, actor, hovered, |h| (vec2(h.xy().0, h.xy().1) - ground).length());
        }
        let mouse = match self.hover_override {
            Some(h) => center(h),
            None => mouse_logical(),
        };
        player::click_action(&self.battle, actor, hovered, |h| (center(h) - mouse).length())
    }

    fn label(&self, i: usize) -> String {
        let s = &self.battle.stacks[i];
        format!("{} {}", side_name(s.side), s.kind.name)
    }

    /// Один ход ИИ.
    fn step(&mut self) {
        let mut action = ai::choose_action(&self.battle);
        // недопустимый ход ИИ не должен вешать бой: пропускаем ход и показываем причину
        if let Err(error) = self.battle.clone().apply(action) {
            eprintln!("AI chose an invalid action {action:?}: {error:?} (round {}, seed {})", self.battle.round, self.seed);
            action = Action::Pass;
        }
        self.do_action(action);
    }

    /// Выполняет действие текущего отряда, готовит сообщение и цифры урона.
    fn do_action(&mut self, action: Action) {
        let Some(actor) = self.battle.current() else {
            return;
        };
        let before: Vec<(u32, u32)> = self
            .battle
            .stacks
            .iter()
            .map(|s| (s.hp_pool, s.count()))
            .collect();
        let secret = !self.seen(actor);
        if self.human && self.battle.stacks[actor].side == Side::Attacker {
            self.moved = true;
        }
        let from_before = self.shown[actor];
        if let Err(error) = self.battle.apply(action) {
            self.message = format!("Invalid action: {error:?}");
            return;
        }

        let who = self.label(actor);
        self.message = if secret {
            "Enemy turn".to_owned()
        } else {
            match action {
            Action::Pass => format!("{who} waits"),
            Action::Move { .. } => format!("{who} moves"),
            Action::Attack { target, .. } => format!("{who} attacks {}", self.label(target)),
            Action::Shoot { target } => format!("{who} shoots {}", self.label(target)),
            Action::Choose { .. } => "Upgrade chosen".to_owned(),
            }
        };
        for notice in self.battle.take_notices() {
            let (i, text) = match notice {
                Notice::Revealed(i) => (i, "Ambush!"),
                Notice::Demoralized(i) => (i, "Demoralized"),
                Notice::LevelUp(i) => (i, "Level up!"),
                Notice::ArmyBoost(i) => (i, "Army boost!"),
            };
            self.floats.push(Floating { pos: self.shown[i], text: text.to_owned(), age: 0.0 });
        }
        // Когда эффекты попаданий начнутся: после подхода и рывка или после полёта стрелы.
        let hit_delay = match action {
            Action::Attack { from, target } => {
                let travel = ((from_before - center(from)).length() / (HEX_SIZE * 12.0)).min(0.3);
                let dir = (center(self.battle.stacks[target].pos) - center(from)).normalize_or_zero();
                self.lunge[actor] = (-travel, dir);
                travel + fx::LUNGE_TIME * 0.45
            }
            Action::Shoot { target } => {
                self.arrows.push(Arrow { owner: actor, from: self.shown[actor], to: self.shown[target], age: 0.0 });
                // выстрел без рывка: только анимация стрелка
                self.lunge[actor] = (0.0, Vec2::ZERO);
                fx::ARROW_TIME
            }
            _ => 0.0,
        };
        for (i, s) in self.battle.stacks.iter().enumerate() {
            let lost = before[i].0 - s.hp_pool;
            if lost > 0 {
                // ответный удар бьёт позже основного
                let delay = if i == actor { hit_delay + 0.3 } else { hit_delay };
                self.hit[i] = -delay;
                if !s.is_alive() {
                    self.fade[i] = -delay;
                }
                let burst = fx::spark_burst(self.seed * 1000 + self.battle.round as u64 * 16 + i as u64, 8);
                for (angle, speed) in burst {
                    self.sparks.push(Spark { owner: i, origin: self.shown[i], angle, speed, age: -delay });
                }
                let dead = before[i].1 - s.count();
                let text = if dead > 0 {
                    format!("-{lost} (-{dead})")
                } else {
                    format!("-{lost}")
                };
                self.floats.push(Floating { pos: self.shown[i], text, age: 0.0 });
            }
        }
    }

    /// Пересобирает бой по плану расстановки (засады заново проверяют укрытие).
    fn rebuild(&mut self) {
        self.battle = Battle::with_obstacles(self.plan.clone(), &self.obstacles, self.seed);
        self.shown = self.battle.stacks.iter().map(stack_center).collect();
    }

    /// Клик по гексу при расстановке: выбрать свой отряд или поставить выбранный (обмен с соседом).
    fn place_click(&mut self, hex: Hex) {
        let at = self.battle.stack_at(hex);
        match (self.selected, at) {
            (Some(sel), _) if scenarios::try_place(&mut self.plan, &self.obstacles, sel, hex) => {
                self.selected = None;
                self.rebuild();
            }
            (_, Some(i)) if scenarios::is_placeable(&self.plan[i]) => self.selected = Some(i),
            _ => self.selected = None,
        }
    }

    /// Начать бой после расстановки.
    fn start_battle(&mut self) {
        self.placing = false;
        self.selected = None;
        self.message = start_message(self.human).to_owned();
    }

    fn update(&mut self, dt: f32) {
        self.battle.set_manual_side(self.human.then_some(Side::Attacker));
        // Ходит ИИ: в режиме игрока за красных, иначе за всех, если нет паузы; пока игрок не выбрал улучшение, бой ждёт.
        let ai_turn = match self.battle.current() {
            Some(_) if self.placing || self.battle.pending_upgrade().is_some() => false,
            Some(actor) if self.human => self.battle.stacks[actor].side == Side::Defender,
            Some(_) => !self.paused,
            None => false,
        };
        if ai_turn {
            self.timer += dt;
            if self.timer >= 0.8 / self.speed {
                self.timer = 0.0;
                self.step();
            }
        }
        let k = 1.0 - (-12.0 * dt).exp();
        for (i, s) in self.battle.stacks.iter().enumerate() {
            let current = self.shown[i];
            self.shown[i] = current + (stack_center(s) - current) * k;
        }
        for f in &mut self.floats {
            f.age += dt;
        }
        self.floats.retain(|f| f.age < FLOAT_LIFETIME);
        for age in self.hit.iter_mut().chain(self.fade.iter_mut()).chain(self.lunge.iter_mut().map(|l| &mut l.0)) {
            if *age < IDLE {
                *age += dt;
            }
        }
        for a in &mut self.arrows {
            a.age += dt;
        }
        self.arrows.retain(|a| a.age < fx::ARROW_TIME);
        for sp in &mut self.sparks {
            sp.age += dt;
        }
        self.sparks.retain(|sp| sp.age < fx::SPARK_TIME);
    }
}

/// Во сколько раз окно больше логической сцены (по меньшей из сторон).
fn fit_scale() -> f32 {
    (screen_width() / L_W).min(screen_height() / L_H)
}

fn view_scale() -> f32 {
    f32::from_bits(SCALE_BITS.load(Ordering::Relaxed))
}

/// Камера: логическая сцена по центру окна с масштабом `fit_scale`.
fn world_camera() -> Camera2D {
    let k = fit_scale();
    Camera2D {
        zoom: vec2(2.0 * k / screen_width(), 2.0 * k / screen_height()),
        target: vec2(L_W / 2.0, L_H / 2.0),
        ..Default::default()
    }
}

/// Положение мыши в логических координатах сцены.
fn mouse_logical() -> Vec2 {
    let (mx, my) = mouse_position();
    let k = fit_scale();
    vec2((mx - screen_width() / 2.0) / k + L_W / 2.0, (my - screen_height() / 2.0) / k + L_H / 2.0)
}

/// Текст в логических координатах: шрифт растеризуется сразу в нужном размере, поэтому чёткий.
fn text_at(text: &str, x: f32, y: f32, size: f32, color: Color) {
    let k = view_scale();
    let params = TextParams { font_size: (size * k).round().max(1.0) as u16, font_scale: 1.0 / k, color, ..Default::default() };
    draw_text_ex(text, x, y, params);
}

fn text_centered(text: &str, x: f32, y: f32, size: u16, color: Color) {
    let k = view_scale();
    let d = measure_text(text, None, (f32::from(size) * k).round().max(1.0) as u16, 1.0 / k);
    text_at(text, x - d.width / 2.0, y, f32::from(size), color);
}

/// Табличка отряда: число существ на тёмной подложке, под ним тонкая полоска здоровья в приглушённом цвете стороны.
/// `(x, y)` — середина строки с числом (по её базовой линии).
fn draw_count_badge(x: f32, y: f32, s: &Stack) {
    let text = s.count().to_string();
    let w = 16.0 + 11.0 * text.len() as f32;
    let (left, top) = (x - w / 2.0, y - 17.0);
    draw_rectangle(left, top, w, 25.0, Color::new(0.07, 0.08, 0.09, 0.72));
    text_centered(&text, x, y, 20, Color::new(0.96, 0.93, 0.85, 1.0));
    let frac = s.hp_pool as f32 / (s.initial_count * s.kind.hp) as f32;
    let (bx, by, bw) = (left + 4.0, y + 3.0, w - 8.0);
    draw_rectangle(bx, by, bw, 3.0, Color::new(1.0, 1.0, 1.0, 0.12));
    let fill = mix(side_color(s.side), Color::new(0.55, 0.55, 0.55, 1.0), 0.3);
    draw_rectangle(bx, by, bw * frac, 3.0, fill);
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t, a.a + (b.a - a.a) * t)
}

/// Фон окна: градиент сверху вниз и затемнение к краям.
fn draw_background() {
    let (w, h) = (screen_width(), screen_height());
    let (top, bottom) = (Color::new(0.13, 0.17, 0.22, 1.0), Color::new(0.05, 0.06, 0.08, 1.0));
    let strips = 64;
    for i in 0..strips {
        let t = i as f32 / strips as f32;
        draw_rectangle(0.0, t * h, w, h / strips as f32 + 1.0, mix(top, bottom, t));
    }
    for i in 0..24 {
        let a = 0.22 * (1.0 - i as f32 / 24.0).powi(2);
        draw_rectangle_lines(i as f32 * 2.0, i as f32 * 2.0, w - i as f32 * 4.0, h - i as f32 * 4.0, 4.0, Color::new(0.0, 0.0, 0.0, a));
    }
}

/// Прямоугольник под полем: от крайних гексов с небольшим полем.
fn board_rect() -> Rect {
    let (mut lo, mut hi) = (vec2(f32::MAX, f32::MAX), vec2(f32::MIN, f32::MIN));
    for row in 0..HEIGHT {
        for col in 0..WIDTH {
            let c = center(Hex::new(col, row));
            lo = lo.min(c);
            hi = hi.max(c);
        }
    }
    let pad = HEX_SIZE + 6.0;
    Rect::new(lo.x - pad, lo.y - pad, hi.x - lo.x + 2.0 * pad, hi.y - lo.y + 2.0 * pad)
}

/// Деревянная рамка с тенью и земляной подложкой.
fn draw_frame() {
    let r = board_rect();
    draw_rectangle(r.x + 5.0, r.y + 8.0, r.w, r.h, Color::new(0.0, 0.0, 0.0, 0.45));
    draw_rectangle(r.x - 8.0, r.y - 8.0, r.w + 16.0, r.h + 16.0, Color::new(0.30, 0.20, 0.11, 1.0));
    draw_rectangle_lines(r.x - 8.0, r.y - 8.0, r.w + 16.0, r.h + 16.0, 3.0, Color::new(0.55, 0.40, 0.20, 1.0));
    draw_rectangle_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 3.0, Color::new(0.80, 0.65, 0.30, 0.8));
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.12, 0.22, 0.11, 1.0));
}

fn draw_board(app: &App) {
    let reach = if app.placing {
        Vec::new()
    } else {
        app.battle.current().map(|i| app.battle.reachable_as_seen(i)).unwrap_or_default()
    };
    let (dark, light) = (Color::new(0.15, 0.30, 0.13, 1.0), Color::new(0.30, 0.47, 0.19, 1.0));
    for row in 0..HEIGHT {
        for col in 0..WIDTH {
            let h = Hex::new(col, row);
            let c = center(h);
            let shade = scenery::tile_shade(app.seed, col, row);
            draw_poly(c.x, c.y, 6, HEX_SIZE - 0.5, 30.0, mix(dark, light, (shade + 1.0) / 2.0));
            for d in scenery::decals(app.seed, col, row) {
                if !app.battle.is_obstacle(h) {
                    draw_decal(c + vec2(d.dx, d.dy) * HEX_SIZE, d.kind, d.v);
                }
            }
            // при выборе своей засады подсвечены гексы у препятствий, иначе обычная зона расстановки
            let ambush_selected = app.selected.is_some_and(|i| app.plan[i].hidden);
            let in_zone = if ambush_selected {
                col <= scenarios::AMBUSH_MAX_COL && app.battle.has_cover(h)
            } else {
                col <= scenarios::PLAYER_ZONE_MAX_COL
            };
            if app.placing && in_zone && !app.battle.is_obstacle(h) {
                draw_poly(c.x, c.y, 6, HEX_SIZE - 1.5, 30.0, Color::new(0.3, 0.55, 1.0, 0.22));
                draw_poly_lines(c.x, c.y, 6, HEX_SIZE - 2.5, 30.0, 1.5, Color::new(0.5, 0.75, 1.0, 0.6));
            }
            if app.selected.is_some_and(|i| app.plan[i].occupies(h)) {
                draw_poly_lines(c.x, c.y, 6, HEX_SIZE - 1.0, 30.0, 4.0, YELLOW);
            }
            if reach.contains(&h) {
                draw_poly(c.x, c.y, 6, HEX_SIZE - 1.5, 30.0, Color::new(1.0, 0.95, 0.55, 0.10));
                draw_poly_lines(c.x, c.y, 6, HEX_SIZE - 2.5, 30.0, 1.5, Color::new(1.0, 0.95, 0.6, 0.45));
            }
            draw_poly_lines(c.x, c.y, 6, HEX_SIZE - 0.5, 30.0, 1.0, Color::new(0.05, 0.14, 0.05, 0.45));
        }
    }
    // препятствия рисуются после всей земли, сверху вниз: нижние ряды закрывают верхние
    for row in 0..HEIGHT {
        for col in 0..WIDTH {
            let h = Hex::new(col, row);
            if app.battle.is_obstacle(h) {
                draw_obstacle(center(h), scenery::obstacle_kind(app.seed, col, row), app.seed, h);
            }
        }
    }
}

fn draw_decal(p: Vec2, kind: DecalKind, v: f32) {
    match kind {
        DecalKind::Tuft => {
            let blade = mix(Color::new(0.22, 0.42, 0.14, 1.0), Color::new(0.45, 0.62, 0.25, 1.0), v);
            for dx in [-2.5, 0.0, 2.5] {
                draw_line(p.x + dx, p.y, p.x + dx * 1.6, p.y - 4.0 - v * 3.0, 1.3, blade);
            }
        }
        DecalKind::Pebble => {
            let r = 1.6 + v * 1.4;
            draw_circle(p.x + 0.6, p.y + 0.8, r, Color::new(0.0, 0.0, 0.0, 0.25));
            draw_circle(p.x, p.y, r, Color::new(0.5, 0.5, 0.48, 1.0));
            draw_circle(p.x - r * 0.3, p.y - r * 0.3, r * 0.4, Color::new(0.7, 0.7, 0.66, 1.0));
        }
        DecalKind::Flower => {
            let petal = match (v * 4.0) as u32 {
                0 => Color::new(0.97, 0.97, 0.92, 1.0),
                1 => Color::new(0.98, 0.85, 0.30, 1.0),
                2 => Color::new(0.93, 0.50, 0.65, 1.0),
                _ => Color::new(0.60, 0.70, 0.98, 1.0),
            };
            draw_line(p.x, p.y + 4.0, p.x, p.y, 1.0, Color::new(0.20, 0.38, 0.12, 1.0));
            draw_circle(p.x, p.y, 2.4, petal);
            draw_circle(p.x, p.y, 0.9, Color::new(0.85, 0.55, 0.1, 1.0));
        }
    }
}

fn draw_obstacle(c: Vec2, kind: ObstacleKind, seed: u64, h: Hex) {
    let jitter = scenery::unit(seed, i64::from(h.col), i64::from(h.row), 5);
    draw_ellipse(c.x + 2.0, c.y + 10.0, HEX_SIZE * 0.62, HEX_SIZE * 0.28, 0.0, Color::new(0.0, 0.0, 0.0, 0.35));
    match kind {
        ObstacleKind::Pine => {
            draw_rectangle(c.x - 3.0, c.y + 2.0, 6.0, 11.0, Color::new(0.45, 0.29, 0.14, 1.0));
            let layers = [(10.0, 22.0, 0.42), (-1.0, 19.0, 0.52), (-11.0, 15.0, 0.62)];
            for (dy, half, g) in layers {
                let base = c.y + dy + 12.0;
                draw_triangle(vec2(c.x - half * 0.6, base), vec2(c.x + half * 0.6, base), vec2(c.x, base - half), Color::new(0.10, g, 0.14, 1.0));
                draw_triangle(vec2(c.x - half * 0.6, base), vec2(c.x, base), vec2(c.x, base - half), Color::new(0.22, g + 0.16, 0.20, 1.0));
            }
        }
        ObstacleKind::Boulder => {
            let r = HEX_SIZE * (0.50 + 0.08 * jitter);
            let tone = |k: f32, a: f32| Color::new(0.30 + 0.34 * k, 0.30 + 0.34 * k, 0.34 + 0.34 * k, a);
            // малый камень сзади
            draw_ellipse(c.x + 11.0, c.y + 8.0, r * 0.38, r * 0.30, 0.0, tone(0.15, 1.0));
            draw_ellipse(c.x + 10.0, c.y + 6.5, r * 0.26, r * 0.18, 0.0, tone(0.55, 1.0));
            // большой: тёмный низ, светлая середина, блик
            draw_ellipse(c.x, c.y + 3.0, r, r * 0.82, 0.0, tone(0.0, 1.0));
            draw_ellipse(c.x - 1.5, c.y + 0.5, r * 0.92, r * 0.72, 0.0, tone(0.45, 1.0));
            draw_ellipse(c.x - 4.0, c.y - 3.0, r * 0.62, r * 0.42, 0.0, tone(0.75, 1.0));
            draw_ellipse(c.x - 6.0, c.y - 5.5, r * 0.28, r * 0.15, 0.0, tone(1.0, 0.8));
            draw_line(c.x + 3.0, c.y - 5.0, c.x + 6.0, c.y + 1.0, 1.2, tone(0.05, 0.7));
            draw_ellipse(c.x - 8.0, c.y + 9.0, 5.0, 2.5, 0.0, Color::new(0.28, 0.50, 0.20, 0.9));
        }
        ObstacleKind::Bush => {
            let leaf = Color::new(0.16, 0.45, 0.15, 1.0);
            let lit = Color::new(0.34, 0.68, 0.22, 1.0);
            for (dx, dy, r) in [(-8.0, 4.0, 11.0), (8.0, 4.0, 11.0), (0.0, -4.0, 13.0), (-3.0, 8.0, 10.0)] {
                draw_circle(c.x + dx, c.y + dy, r, leaf);
            }
            for (dx, dy, r) in [(-9.0, 1.0, 5.0), (6.0, -2.0, 6.0), (-1.0, -8.0, 6.0)] {
                draw_circle(c.x + dx, c.y + dy, r, lit);
            }
            for (dx, dy) in [(-6.0, 5.0), (7.0, 1.0), (1.0, 9.0)] {
                draw_circle(c.x + dx, c.y + dy, 1.8, Color::new(0.85, 0.15, 0.2, 1.0));
            }
        }
    }
}

/// Фигурка существа с масштабом `z` (при 1.0 около 26 пикселей по высоте). `c` — центр, `flip` = -1
/// зеркалит фигуру (смотрит влево). Рисуется из примитивов с тёмным контуром; все смотрят вправо.
fn draw_emblem(name: &str, c: Vec2, z: f32, flip: f32, a: f32) {
    // лучник и всадники нарисованы со смещением: возвращаем их в центр значка
    let c = if name == "Archer" { c - vec2(4.0 * z * flip, 0.0) } else { c };
    let col = |r: f32, g: f32, b: f32| Color::new(r, g, b, a);
    let (ol, skin, white, gold, red) = (col(0.07, 0.07, 0.09), col(0.96, 0.79, 0.62), col(0.96, 0.96, 0.92), col(1.0, 0.85, 0.30), col(0.88, 0.2, 0.2));
    let (steel, dsteel, wood, leather, boot) = (col(0.78, 0.82, 0.88), col(0.50, 0.55, 0.64), col(0.62, 0.42, 0.20), col(0.52, 0.34, 0.17), col(0.34, 0.21, 0.11));
    let (green, deep, cloth) = (col(0.36, 0.68, 0.32), col(0.18, 0.40, 0.20), col(0.50, 0.38, 0.24));
    let line = |x1: f32, y1: f32, x2: f32, y2: f32, w: f32, color: Color| draw_line(c.x + x1 * z * flip, c.y + y1 * z, c.x + x2 * z * flip, c.y + y2 * z, w * z, color);
    let tri = |p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), color: Color| {
        draw_triangle(c + vec2(p1.0 * flip, p1.1) * z, c + vec2(p2.0 * flip, p2.1) * z, c + vec2(p3.0 * flip, p3.1) * z, color)
    };
    let circ = |x: f32, y: f32, r: f32, color: Color| draw_circle(c.x + x * z * flip, c.y + y * z, r * z, color);
    let rect = |x: f32, y: f32, w: f32, h: f32, color: Color| {
        let (x1, x2) = (x * flip, (x + w) * flip);
        draw_rectangle(c.x + x1.min(x2) * z, c.y + y * z, (x2 - x1).abs() * z, h * z, color)
    };
    let ellipse = |x: f32, y: f32, rx: f32, ry: f32, color: Color| draw_ellipse(c.x + x * z * flip, c.y + y * z, rx * z, ry * z, 0.0, color);
    // детали с контуром
    let limb = |x1: f32, y1: f32, x2: f32, y2: f32, w: f32, color: Color| {
        line(x1, y1, x2, y2, w + 1.2, ol);
        line(x1, y1, x2, y2, w, color);
    };
    let blob = |x: f32, y: f32, r: f32, color: Color| {
        circ(x, y, r + 0.7, ol);
        circ(x, y, r, color);
    };
    let oval = |x: f32, y: f32, rx: f32, ry: f32, color: Color| {
        ellipse(x, y, rx + 0.7, ry + 0.7, ol);
        ellipse(x, y, rx, ry, color);
    };
    // четырёхугольник по четырём углам (по часовой) с контуром
    let quad = |p: [(f32, f32); 4], color: Color| {
        tri(p[0], p[1], p[2], color);
        tri(p[0], p[2], p[3], color);
        for i in 0..4 {
            line(p[i].0, p[i].1, p[(i + 1) % 4].0, p[(i + 1) % 4].1, 0.9, ol);
        }
    };
    // ноги и сапоги, общие для двуногих
    let legs = |trousers: Color, boots: Color| {
        limb(-1.5, 6.0, -3.5, 12.5, 3.2, trousers);
        limb(1.5, 6.0, 4.5, 12.5, 3.2, trousers);
        blob(-3.8, 13.2, 2.0, boots);
        blob(5.0, 13.2, 2.0, boots);
    };
    let pi = std::f32::consts::PI;
    match name {
        "Spearman" => {
            let tunic = col(0.66, 0.48, 0.27);
            // копьё за спиной, вымпел
            limb(6.5, 13.0, 8.0, -13.0, 1.3, wood);
            tri((8.0, -18.0), (6.6, -13.0), (9.4, -13.0), steel);
            tri((7.7, -12.0), (12.5, -10.5), (7.5, -8.8), red);
            legs(cloth, boot);
            quad([(-5.0, -4.0), (5.0, -4.0), (4.5, 7.5), (-4.5, 7.5)], tunic);
            limb(-4.7, 3.6, 4.7, 3.6, 1.6, leather);
            // голова в шлеме-шапке
            blob(0.2, -9.0, 4.1, skin);
            blob(-0.3, -11.3, 4.3, steel);
            rect(-4.2, -10.4, 9.2, 1.0, dsteel);
            circ(2.5, -8.8, 0.55, ol);
            // круглый щит и рука с копьём
            blob(3.3, 1.8, 4.8, leather);
            circ(3.3, 1.8, 1.5, steel);
            limb(3.0, -3.0, 7.2, -3.6, 2.6, tunic);
            blob(7.6, -3.6, 1.4, skin);
        }
        "Archer" => {
            // плащ и колчан со стрелами за спиной
            tri((-3.5, -4.0), (-9.5, 9.5), (-2.0, 7.5), deep);
            limb(-4.0, -6.0, -6.8, 1.5, 2.8, leather);
            tri((-4.2, -7.0), (-3.4, -10.5), (-5.2, -9.8), red);
            tri((-3.4, -7.0), (-1.8, -10.0), (-3.0, -10.6), gold);
            legs(cloth, boot);
            quad([(-5.0, -4.0), (5.0, -4.0), (4.5, 7.5), (-4.5, 7.5)], green);
            limb(-4.7, 3.6, 4.7, 3.6, 1.6, leather);
            rect(-0.9, 2.7, 1.8, 1.8, gold);
            blob(-0.3, -9.6, 5.0, green);
            oval(1.8, -8.6, 2.7, 2.9, skin);
            circ(2.9, -9.1, 0.55, ol);
            line(1.8, -10.1, 4.0, -10.4, 0.6, ol);
            // лук: дуга и тетива
            let arc = |t: f32| (11.0 + 4.4 * (pi * t).sin(), -13.0 + 18.0 * t);
            for (w, color) in [(2.0, ol), (1.2, col(0.68, 0.45, 0.22))] {
                for i in 0..10 {
                    let (p, q) = (arc(i as f32 / 10.0), arc((i + 1) as f32 / 10.0));
                    line(p.0, p.1, q.0, q.1, w, color);
                }
            }
            line(11.0, -13.0, 4.0, -3.8, 0.5, white);
            line(4.0, -3.8, 11.0, 5.0, 0.5, white);
            line(4.0, -3.8, 15.0, -4.0, 0.9, col(0.93, 0.88, 0.72));
            tri((17.4, -4.0), (14.6, -5.1), (14.6, -2.9), steel);
            tri((4.0, -3.8), (2.2, -5.2), (2.2, -2.4), red);
            limb(3.0, -3.5, 10.5, -4.0, 2.8, green);
            blob(11.0, -4.0, 1.5, skin);
            limb(-1.5, -3.0, -2.5, -1.0, 2.6, green);
            limb(-2.5, -1.0, 3.8, -3.6, 2.4, green);
            blob(4.0, -3.7, 1.3, skin);
        }
        "Gryphon" => {
            let fur = col(0.84, 0.60, 0.26);
            let feather = col(0.97, 0.94, 0.86);
            let beak = col(1.0, 0.78, 0.2);
            // дальнее крыло
            tri((-1.0, -1.0), (-9.0, -14.0), (3.0, -8.0), col(0.86, 0.80, 0.66));
            // хвост и задние лапы
            limb(-8.0, 2.0, -13.0, 5.0, 1.8, fur);
            blob(-13.2, 5.4, 1.6, col(0.62, 0.40, 0.16));
            limb(-4.5, 5.0, -6.0, 12.0, 2.6, fur);
            limb(-1.5, 5.5, -2.0, 12.0, 2.6, fur);
            tri((-6.5, 13.5), (-4.0, 13.5), (-5.6, 11.8), beak);
            // тело
            oval(-1.0, 2.5, 8.0, 5.0, fur);
            // передние орлиные лапы
            limb(4.0, 5.0, 6.5, 11.5, 2.4, beak);
            limb(6.5, 4.0, 9.5, 10.0, 2.4, beak);
            tri((5.2, 13.2), (8.0, 13.0), (6.8, 11.0), ol);
            tri((8.6, 12.0), (11.2, 11.0), (9.8, 9.0), ol);
            // шея, голова, клюв
            limb(5.0, 0.0, 8.0, -6.0, 4.4, feather);
            blob(8.8, -8.0, 3.3, feather);
            tri((11.4, -9.2), (11.6, -6.4), (15.5, -7.2), beak);
            circ(9.7, -8.8, 0.65, ol);
            tri((7.0, -11.0), (6.0, -14.5), (9.0, -11.5), beak);
            // ближнее крыло поверх
            for (tip, color) in [((-4.5, -15.5), feather), ((-8.5, -9.0), col(0.90, 0.86, 0.74))] {
                tri((1.0, 1.0), tip, (7.5, -6.5), color);
                line(1.0, 1.0, tip.0, tip.1, 0.9, ol);
                line(tip.0, tip.1, 7.5, -6.5, 0.9, ol);
            }
            line(0.0, -1.0, -3.0, -9.0, 0.5, dsteel);
            line(2.5, -2.0, 0.0, -10.0, 0.5, dsteel);
        }
        "Knight" => {
            let tabard = col(0.78, 0.16, 0.18);
            let shield_blue = col(0.20, 0.34, 0.72);
            // плюмаж
            tri((-0.5, -13.0), (-6.5, -17.0), (-4.0, -11.0), red);
            legs(dsteel, boot);
            quad([(-5.0, -4.0), (5.0, -4.0), (4.5, 7.5), (-4.5, 7.5)], steel);
            tri((-3.0, 1.0), (3.0, 1.0), (4.5, 9.0), tabard);
            tri((-3.0, 1.0), (4.5, 9.0), (-4.5, 9.0), tabard);
            limb(-4.7, 3.6, 4.7, 3.6, 1.5, leather);
            // меч за спиной в поднятой руке
            limb(-3.0, -3.0, -6.5, 0.0, 2.6, steel);
            limb(-6.5, 0.0, -8.5, -13.0, 1.4, col(0.92, 0.94, 0.98));
            line(-9.8, -3.0, -6.8, -3.4, 1.4, gold);
            blob(-6.6, 0.0, 1.5, dsteel);
            // шлем с забралом
            blob(0.0, -9.2, 4.5, steel);
            rect(0.4, -9.9, 4.6, 1.4, ol);
            // щит-капля
            quad([(3.5, -3.5), (10.5, -3.5), (10.5, 2.0), (7.0, 9.5)], shield_blue);
            tri((3.5, -3.5), (7.0, 9.5), (3.5, 2.0), shield_blue);
            line(7.0, -3.0, 7.0, 7.0, 1.1, gold);
            line(4.0, 0.5, 10.0, 0.5, 1.1, gold);
            limb(3.0, -3.0, 4.5, -1.5, 2.4, steel);
        }
        "Zealot" => {
            let robe = col(0.94, 0.90, 0.78);
            let trim = col(0.86, 0.62, 0.15);
            // посох со светящимся навершием
            limb(7.5, 13.5, 7.5, -12.0, 1.3, wood);
            circ(7.5, -14.5, 4.8, Color::new(1.0, 0.9, 0.4, a * 0.28));
            blob(7.5, -14.5, 2.3, gold);
            circ(6.8, -15.2, 0.8, white);
            // ряса
            tri((-4.5, -4.0), (4.5, -4.0), (7.0, 13.5), robe);
            tri((-4.5, -4.0), (7.0, 13.5), (-7.0, 13.5), robe);
            line(-4.5, -4.0, -7.0, 13.5, 0.9, ol);
            line(4.5, -4.0, 7.0, 13.5, 0.9, ol);
            line(-7.0, 13.5, 7.0, 13.5, 0.9, ol);
            limb(-6.4, 12.3, 6.4, 12.3, 1.1, trim);
            limb(-4.6, 3.0, 4.6, 3.0, 1.3, leather);
            line(0.0, -3.5, 0.0, 12.0, 0.5, trim);
            // голова, капюшон, борода
            blob(-0.3, -9.6, 4.8, robe);
            oval(1.6, -8.6, 2.6, 2.8, skin);
            tri((0.6, -6.4), (3.6, -6.4), (2.2, -3.6), col(0.86, 0.86, 0.9));
            circ(2.7, -9.0, 0.55, ol);
            // руки: одна держит посох, другая колдует
            limb(3.0, -2.5, 7.4, -3.0, 2.6, robe);
            blob(7.6, -3.0, 1.4, skin);
            limb(-2.5, -2.5, -6.5, -6.0, 2.4, robe);
            blob(-7.0, -6.6, 1.3, skin);
            circ(-8.0, -9.0, 1.5, Color::new(1.0, 0.9, 0.4, a * 0.9));
            circ(-8.0, -9.0, 3.0, Color::new(1.0, 0.9, 0.4, a * 0.25));
        }
        "Champion" => {
            let blue = col(0.18, 0.28, 0.62);
            // плащ
            tri((-4.5, -4.0), (-11.0, 11.0), (-2.0, 8.5), col(0.62, 0.12, 0.16));
            legs(dsteel, boot);
            quad([(-6.0, -4.5), (6.0, -4.5), (5.2, 7.5), (-5.2, 7.5)], steel);
            tri((-3.0, 0.0), (3.0, 0.0), (0.0, 8.0), blue);
            limb(-5.0, 3.6, 5.0, 3.6, 1.6, gold);
            // наплечники
            blob(-6.2, -3.5, 2.8, dsteel);
            blob(6.2, -3.5, 2.8, dsteel);
            circ(6.2, -3.5, 1.1, gold);
            // большой шлем с рогами
            tri((-4.0, -12.0), (-8.5, -17.5), (-2.2, -13.8), gold);
            tri((4.0, -12.0), (8.5, -17.5), (2.2, -13.8), gold);
            blob(0.0, -9.3, 4.8, steel);
            rect(0.3, -10.0, 5.0, 1.5, ol);
            rect(0.3, -7.8, 4.2, 0.8, ol);
            // двуручный меч перед собой
            limb(8.0, 13.0, 8.0, -12.0, 2.0, col(0.92, 0.94, 0.98));
            tri((8.0, -17.0), (6.6, -12.0), (9.4, -12.0), col(0.92, 0.94, 0.98));
            rect(4.8, 3.6, 6.4, 1.4, gold);
            limb(5.0, -2.5, 8.0, 4.0, 3.0, steel);
            blob(8.0, 4.4, 1.6, dsteel);
            blob(8.0, 7.2, 1.5, dsteel);
        }
        "Seraph" => {
            let robe = col(0.97, 0.96, 0.92);
            let wing = col(0.94, 0.95, 1.0);
            let wing_dark = col(0.80, 0.84, 0.96);
            let flame = col(1.0, 0.62, 0.15);
            // крылья
            for side in [-1.0f32, 1.0] {
                tri((side * 1.0, -3.0), (side * 13.0, -16.0), (side * 10.5, -1.0), wing);
                tri((side * 1.0, -2.0), (side * 12.5, -9.5), (side * 9.5, 7.0), wing_dark);
                line(side * 1.0, -3.0, side * 13.0, -16.0, 0.9, ol);
                line(side * 13.0, -16.0, side * 10.5, -1.0, 0.9, ol);
                line(side * 12.5, -9.5, side * 9.5, 7.0, 0.9, ol);
            }
            // одеяние
            tri((-4.5, -4.0), (4.5, -4.0), (6.0, 13.5), robe);
            tri((-4.5, -4.0), (6.0, 13.5), (-6.0, 13.5), robe);
            line(-4.5, -4.0, -6.0, 13.5, 0.9, ol);
            line(4.5, -4.0, 6.0, 13.5, 0.9, ol);
            line(-6.0, 13.5, 6.0, 13.5, 0.9, ol);
            limb(-5.6, 12.3, 5.6, 12.3, 1.0, gold);
            limb(-4.4, 3.0, 4.4, 3.0, 1.3, gold);
            // голова с золотыми волосами и нимбом
            oval(0.0, -15.5, 4.6, 1.4, gold);
            blob(-0.4, -9.6, 4.6, gold);
            oval(1.5, -8.7, 2.7, 2.9, skin);
            circ(2.6, -9.1, 0.55, ol);
            // пылающий меч в поднятой руке
            limb(2.5, -2.5, 7.5, -6.5, 2.6, robe);
            blob(8.0, -6.8, 1.4, skin);
            limb(8.0, -6.8, 12.5, -17.5, 1.9, col(1.0, 0.95, 0.7));
            limb(8.0, -6.8, 12.5, -17.5, 0.9, flame);
            tri((13.0, -20.5), (11.2, -16.5), (14.4, -17.0), flame);
            line(5.8, -9.4, 10.2, -7.4, 1.4, gold);
        }
        "Scout" => {
            let cloak = col(0.34, 0.38, 0.40);
            let dcloak = col(0.20, 0.23, 0.25);
            // плащ, ноги в сапогах, туника
            tri((-3.5, -4.0), (-8.5, 9.0), (-2.0, 7.5), dcloak);
            legs(dcloak, boot);
            quad([(-4.5, -4.0), (4.5, -4.0), (4.0, 7.5), (-4.0, 7.5)], cloak);
            limb(-4.2, 3.6, 4.2, 3.6, 1.5, leather);
            // капюшон с лицом в тени
            blob(-0.2, -9.4, 4.8, cloak);
            oval(1.7, -8.6, 2.5, 2.7, col(0.55, 0.45, 0.38));
            circ(2.7, -9.0, 0.55, ol);
            // подзорная труба у глаза и кинжал на поясе
            limb(3.0, -3.5, 5.5, -7.5, 2.4, cloak);
            limb(5.5, -7.5, 10.5, -9.5, 1.9, wood);
            circ(10.8, -9.6, 1.5, steel);
            limb(-1.5, -3.0, -3.0, 0.0, 2.4, cloak);
            tri((-6.5, 3.0), (-8.5, 3.6), (-7.5, 9.0), steel);
        }
        other => text_centered(&other[..1], c.x, c.y + 5.0 * z, 20, white),
    }
}

/// Размеры плоской подставки-овала под отрядом.
const BASE_RX: f32 = 21.0;
const BASE_RY: f32 = 8.5;
const BASE_DY: f32 = 13.0;
const EMBLEM_ZOOM: f32 = 1.4; // было 1.75: фигурки меньше на 20 %

/// Сколько фигурок рисовать: три, пока в отряде больше двух третей начального числа, две — больше трети,
/// иначе одна; не больше, чем существ осталось. Армия на поле «тает» вместе с потерями.
fn figure_count(count: u32, initial: u32) -> usize {
    let by_loss = if count * 3 > initial * 2 {
        3
    } else if count * 3 > initial {
        2
    } else {
        1
    };
    by_loss.min(count.max(1) as usize)
}

/// Группа из `n` фигурок (1..=3). Возвращает масштаб фигурки и смещения от центра отряда,
/// сверху вниз (дальние рисуются первыми).
fn figure_group(n: usize) -> (f32, Vec<Vec2>) {
    match n {
        1 => (EMBLEM_ZOOM, vec![vec2(0.0, 0.0)]),
        2 => (EMBLEM_ZOOM * 0.82, vec![vec2(8.0, -3.0), vec2(-8.0, 3.0)]),
        _ => (EMBLEM_ZOOM * 0.72, vec![vec2(0.0, -9.0), vec2(-12.0, 3.0), vec2(12.0, 3.0)]),
    }
}

fn draw_stacks(app: &App) {
    let visible = |i: usize, s: &Stack| app.seen(i) && (s.is_alive() || app.fade[i] < fx::FADE_TIME);
    for (i, s) in app.battle.stacks.iter().enumerate().filter(|(i, s)| visible(*i, s)) {
        let mut p = app.shown[i];
        let (lunge_age, dir) = app.lunge[i];
        if (0.0..fx::LUNGE_TIME).contains(&lunge_age) {
            let o = fx::lunge_offset((dir.x, dir.y), lunge_age / fx::LUNGE_TIME, HEX_SIZE * 0.55);
            p += vec2(o.0, o.1);
        }
        let hit_age = app.hit[i];
        let hit = (0.0..fx::HIT_TIME).contains(&hit_age).then(|| hit_age / fx::HIT_TIME);
        if let Some(t) = hit {
            let o = fx::shake_offset(t, 4.0);
            p += vec2(o.0, o.1);
        }
        let alive = s.is_alive();
        let fade = if alive || app.fade[i] < 0.0 { 1.0 } else { 1.0 - app.fade[i] / fx::FADE_TIME };
        let alpha = if s.invisible() { 0.45 } else { fade };
        let awaiting = app.battle.pending_upgrade().is_some_and(|(p, _)| p == i);
        let current = (app.battle.current() == Some(i) && !app.placing && !app.battle.pending_upgrade().is_some()) || awaiting;
        let team = side_color(s.side);
        // плоская подставка цвета стороны: без кругов вокруг фигуры
        let base = vec2(p.x, p.y + BASE_DY);
        draw_ellipse(base.x + 2.0, base.y + 2.5, BASE_RX, BASE_RY, 0.0, Color::new(0.0, 0.0, 0.0, 0.35 * fade));
        draw_ellipse(base.x, base.y, BASE_RX, BASE_RY, 0.0, Color::new(team.r, team.g, team.b, 0.9 * alpha));
        draw_ellipse(base.x, base.y - 1.5, BASE_RX * 0.75, BASE_RY * 0.55, 0.0, Color::new(1.0, 1.0, 1.0, 0.18 * alpha));
        if current {
            let pulse = 3.0 + (get_time() as f32 * 6.0).sin().abs() * 1.5;
            draw_ellipse_lines(base.x, base.y, BASE_RX + 4.0, BASE_RY + 2.5, 0.0, pulse, YELLOW);
        }
        // точка на подставке в сторону, куда смотрит отряд
        let a = s.facing as f32 * std::f32::consts::FRAC_PI_3;
        draw_circle(base.x + a.cos() * BASE_RX * 0.85, base.y - a.sin() * BASE_RY * 0.85, 3.0, Color::new(1.0, 1.0, 1.0, fade));
        let centre = p + vec2(0.0, -4.0);
        // фигура смотрит туда, куда обращён отряд
        let flip = if matches!(s.facing, 2..=4) { -1.0 } else { 1.0 };
        let (zoom, offsets) = figure_group(figure_count(s.count(), s.initial_count));
        let k = zoom / EMBLEM_ZOOM;
        for offset in offsets {
            let figure = centre + offset;
            draw_ellipse(figure.x + 2.0, figure.y + 3.0, 12.0 * k, 15.0 * k, 0.0, Color::new(0.0, 0.0, 0.0, 0.18 * alpha));
            draw_emblem(s.kind.name, figure, zoom, flip, alpha);
            if let Some(t) = hit {
                draw_ellipse(figure.x, figure.y, 14.0 * k, 17.0 * k, 0.0, Color::new(1.0, 1.0, 1.0, 0.5 * (1.0 - t)));
            }
        }
        if alive && s.marked {
            text_centered("x2", p.x + BASE_RX, p.y - 24.0, 18, Color::new(1.0, 0.3, 0.25, 1.0));
        }
        if alive {
            draw_count_badge(base.x, base.y + 5.5, s);
        }
    }
}

/// Стрелы в полёте и искры от попаданий (только у видимых отрядов).
fn draw_effects(app: &App) {
    for a in app.arrows.iter().filter(|a| a.age >= 0.0 && app.seen(a.owner)) {
        let t = a.age / fx::ARROW_TIME;
        let tip = fx::arrow_pos((a.from.x, a.from.y), (a.to.x, a.to.y), t, 28.0);
        let tail = fx::arrow_pos((a.from.x, a.from.y), (a.to.x, a.to.y), (t - 0.12).max(0.0), 28.0);
        let (tip, tail) = (vec2(tip.0, tip.1), vec2(tail.0, tail.1));
        draw_line(tail.x, tail.y, tip.x, tip.y, 2.5, Color::new(0.55, 0.38, 0.18, 1.0));
        let d = (tip - tail).normalize_or_zero();
        let n = vec2(-d.y, d.x);
        draw_triangle(tip + d * 6.0, tip + n * 3.0, tip - n * 3.0, Color::new(0.85, 0.85, 0.88, 1.0));
    }
    for sp in app.sparks.iter().filter(|sp| sp.age >= 0.0 && app.seen(sp.owner)) {
        let t = sp.age / fx::SPARK_TIME;
        let p = fx::spark_pos((sp.origin.x, sp.origin.y), sp.angle, sp.speed, t);
        draw_circle(p.0, p.1, 3.2 * (1.0 - t) + 0.8, Color::new(1.0, 0.75 - 0.4 * t, 0.2, 1.0 - t));
    }
}

/// Подсказка для игрока: куда пойдёт отряд или кого и откуда он ударит (с ожидаемым уроном).
fn draw_preview(app: &App) {
    let (Some(actor), Some(action)) = (app.player_turn(), app.preview()) else {
        return;
    };
    let outline = |h: Hex| {
        let c = center(h);
        draw_poly_lines(c.x, c.y, 6, HEX_SIZE - 1.5, 30.0, 3.0, WHITE);
    };
    match action {
        Action::Move { to } => outline(to),
        Action::Attack { from, target } => {
            let red = Color::new(1.0, 0.35, 0.3, 1.0);
            let enemy = &app.battle.stacks[target];
            outline(from);
            let (a, b) = (center(from), center(enemy.pos));
            draw_line(a.x, a.y, b.x, b.y, 3.0, red);
            let p = app.shown[target];
            draw_ellipse_lines(p.x, p.y + BASE_DY, BASE_RX + 5.0, BASE_RY + 3.0, 0.0, 3.0, red);
            let me = &app.battle.stacks[actor];
            let damage = expected_damage(me, enemy) * ai::bonus(me, enemy, from);
            text_centered(&format!("~{damage:.0}"), p.x, p.y - HEX_SIZE - 12.0, 24, Color::new(1.0, 0.9, 0.5, 1.0));
        }
        Action::Shoot { target } => {
            let red = Color::new(1.0, 0.35, 0.3, 1.0);
            let enemy = &app.battle.stacks[target];
            let (a, b) = (app.shown[actor], app.shown[target]);
            draw_line(a.x, a.y, b.x, b.y, 2.0, red);
            draw_ellipse_lines(b.x, b.y + BASE_DY, BASE_RX + 5.0, BASE_RY + 3.0, 0.0, 3.0, red);
            let me = &app.battle.stacks[actor];
            let damage = expected_shot_damage(me, enemy)
                * ai::bonus(me, enemy, me.pos)
                * f64::from(app.battle.cover_permille(actor, target))
                * f64::from(app.battle.spotter_permille(actor, target))
                / 1_000_000.0;
            text_centered(&format!("shot ~{damage:.0}"), b.x, b.y - HEX_SIZE - 12.0, 24, Color::new(1.0, 0.9, 0.5, 1.0));
        }
        Action::Pass | Action::Choose { .. } => {}
    }
}

fn draw_floats(app: &App) {
    for f in &app.floats {
        let alpha = (1.0 - f.age / FLOAT_LIFETIME).clamp(0.0, 1.0);
        let y = f.pos.y - 30.0 - f.age * 28.0;
        text_centered(&f.text, f.pos.x, y, 24, Color::new(1.0, 0.85, 0.3, alpha));
    }
}

fn draw_hud(app: &App, diff: &Difficulty, records: &Records) {
    let state = if app.placing {
        "PLACE YOUR ARMY"
    } else if app.battle.pending_upgrade().is_some() {
        "CHOOSE UPGRADE"
    } else if app.battle.outcome() != Outcome::Ongoing {
        "FINISHED"
    } else if app.human {
        if app.player_turn().is_some() { "YOUR TURN" } else { "ENEMY TURN" }
    } else if app.paused {
        "PAUSED"
    } else {
        "PLAYING"
    };
    let header = format!(
        "Round {}    Seed {}    Speed x{}    {}",
        app.battle.round, app.seed, app.speed, state
    );
    text_at(&header, 20.0, 28.0, 24.0, WHITE);
    let message = match app.battle.pending_upgrade() {
        Some((i, options)) => {
            let choices: Vec<String> = options.iter().enumerate().map(|(k, o)| format!("{}: {}", k + 1, o.label())).collect();
            format!("{} reached level {}!  {}", app.label(i), app.battle.stacks[i].level, choices.join("   "))
        }
        None => app.message.clone(),
    };
    let message_color = if app.battle.pending_upgrade().is_some() { YELLOW } else { Color::new(0.8, 0.85, 0.95, 1.0) };
    text_at(&message, 20.0, 52.0, 22.0, message_color);

    let losses = format!(
        "Losses (cost):  Blue {}   Red {}",
        app.battle.loss_value(Side::Attacker),
        app.battle.loss_value(Side::Defender)
    );
    text_at(&losses, 20.0, 76.0, 20.0, Color::new(0.6, 0.65, 0.75, 1.0));
    if app.human && !app.encounter {
        let level = diff.level();
        let limit = match diff.limit(&app.battle) {
            Some(l) if level.factor.is_finite() => format!("limit {l:.0}"),
            Some(_) => "any victory".to_owned(),
            None => "computing optimum...".to_owned(),
        };
        let lock = if app.moved { "" } else { "  (L: change)" };
        let best = records.best(SCENARIO).map_or("-", |i| LEVELS[i].name);
        let text = format!("Level {}: {limit}{lock}   |   Best: {best}", level.name);
        text_at(&text, 580.0, 28.0, 20.0, Color::new(0.85, 0.8, 0.5, 1.0));
        if app.battle.outcome() != Outcome::Ongoing {
            let (text, color) = achievement_text(diff.achieved(&app.battle), diff.level, diff.optimum.is_some(), app.new_best);
            text_at(&text, 390.0, 76.0, 24.0, color);
        }
    }
    let banner = match app.battle.outcome() {
        Outcome::Winner(side) => Some(format!("{} WINS", side_name(side).to_uppercase())),
        Outcome::Draw => Some("DRAW".to_owned()),
        Outcome::Ongoing => None,
    };
    if let Some(text) = banner {
        text_at(&text, 520.0, 52.0, 34.0, YELLOW);
    }

    // правая панель: армии, ниже допуски потерь по уровням
    let (px, pw) = (930.0, 300.0);
    draw_rectangle(px, 90.0, pw, 570.0, Color::new(0.0, 0.0, 0.0, 0.28));
    draw_rectangle_lines(px, 90.0, pw, 570.0, 2.0, Color::new(0.55, 0.40, 0.20, 0.7));
    text_at("Armies", px + 16.0, 120.0, 26.0, Color::new(0.9, 0.85, 0.6, 1.0));
    // по одной строке на отряд: имя и число, здоровье, выстрелы; сначала синие, потом красные
    let mut row = 0;
    let mouse = mouse_logical();
    // карточка отряда на поле: правая кнопка мыши (как в HoMM), пока она зажата
    let board_tip = if is_mouse_button_down(MouseButton::Right) {
        app.hovered().and_then(|h| {
            app.battle.stacks.iter().enumerate().find(|(i, s)| s.is_alive() && s.occupies(h) && app.seen(*i)).map(|(i, _)| i)
        })
    } else {
        None
    };
    let mut tip = board_tip;
    for side in [Side::Attacker, Side::Defender] {
        for (i, s) in app.battle.stacks.iter().enumerate().filter(|(i, s)| s.side == side && app.seen(*i)) {
            let y = 146.0 + row as f32 * 19.0;
            row += 1;
            if s.is_alive() && Rect::new(px, y - 15.0, pw, 19.0).contains(mouse) {
                tip = Some(i);
            }
            let color = if s.is_alive() { side_color(s.side) } else { GRAY };
            if s.is_alive() {
                let level = if s.level > 0 { format!(" L{}", s.level) } else { String::new() };
                text_at(&format!("{} x{}{level}", s.kind.name, s.count()), px + 14.0, y, 18.0, color);
                text_at(&format!("{}/{}", s.hp_pool, s.initial_count * s.kind.hp), px + 168.0, y, 17.0, color);
                if s.kind.shots > 0 {
                    text_at(&format!("s{}", s.shots_left), px + 262.0, y, 17.0, color);
                }
            } else {
                text_at(&format!("{} (destroyed)", s.kind.name), px + 14.0, y, 18.0, color);
            }
        }
        row += 1; // зазор между сторонами
    }
    if app.encounter {
        let loss = app.battle.loss_value(Side::Attacker);
        text_at("Encounter", px + 16.0, 516.0, 24.0, Color::new(0.9, 0.85, 0.6, 1.0));
        text_at(&format!("Your losses: {loss}"), px + 16.0, 546.0, 21.0, WHITE);
        text_at("Survivors stay in the hero's army", px + 16.0, 572.0, 18.0, GRAY);
    } else if app.human {
        let finished = app.battle.outcome() != Outcome::Ongoing;
        let loss = f64::from(app.battle.loss_value(Side::Attacker));
        let achieved = if finished { diff.achieved(&app.battle) } else { None };
        text_at("Loss limits", px + 16.0, 516.0, 24.0, Color::new(0.9, 0.85, 0.6, 1.0));
        text_at(&format!("lost {loss:.0}"), px + 190.0, 516.0, 20.0, WHITE);
        let floor = cheapest_player_unit(&app.battle);
        for (i, level) in LEVELS.iter().enumerate() {
            let y = 544.0 + i as f32 * 26.0;
            let limit = diff.optimum.map(|o| difficulty::loss_limit(o, floor, *level));
            let ok = limit.is_none_or(|l| loss <= l);
            let color = if achieved == Some(i) {
                YELLOW
            } else if limit.is_none() {
                GRAY
            } else if ok {
                Color::new(0.55, 0.9, 0.55, 1.0)
            } else {
                Color::new(0.9, 0.45, 0.4, 1.0)
            };
            let mark = if i == diff.level { ">" } else { " " };
            let limit_text = match limit {
                Some(l) if l.is_finite() => format!("{l:.0}"),
                Some(_) => "any win".to_owned(),
                None => "...".to_owned(),
            };
            let status = if achieved == Some(i) { "PASSED" } else if limit.is_none() { "" } else if ok { "ok" } else { "over" };
            text_at(&format!("{mark} {}", level.name), px + 16.0, y, 21.0, color);
            text_at(&limit_text, px + 130.0, y, 21.0, color);
            text_at(status, px + 220.0, y, 21.0, color);
        }
    }
    if let Some(i) = tip {
        let s = &app.battle.stacks[i];
        let k = &s.kind;
        let mut lines = vec![
            format!("{} ({}) x{}", k.name, side_name(s.side), s.count()),
            format!("Attack {}  Defense {}", k.attack + s.atk_bonus, k.defense + s.def_bonus),
            format!("Damage {}-{}  HP {}", k.dmg_min + s.dmg_bonus, k.dmg_max + s.dmg_bonus, k.hp),
            format!("Speed {}  Cost {}", k.speed, k.cost),
        ];
        if k.shots > 0 {
            lines.push(format!("Shots {}/{}", s.shots_left, k.shots));
        }
        if k.scout {
            lines.push("Scout".to_owned());
        }
        if s.level > 0 {
            lines.push(format!("Level {}  Luck {}  Morale {}", s.level, s.luck, s.morale));
        }
        if s.marked {
            lines.push("Spotted a scout: x2 fire".to_owned());
        }
        let (w, h) = (230.0, 12.0 + lines.len() as f32 * 22.0);
        let x = (mouse.x + 16.0).min(L_W - w - 4.0);
        let y = (mouse.y + 16.0).min(L_H - h - 4.0);
        draw_rectangle(x, y, w, h, Color::new(0.05, 0.06, 0.1, 0.92));
        draw_rectangle_lines(x, y, w, h, 2.0, Color::new(0.55, 0.40, 0.20, 0.9));
        for (n, line) in lines.iter().enumerate() {
            text_at(line, x + 10.0, y + 24.0 + n as f32 * 22.0, 19.0, WHITE);
        }
    }
    if let Some((i, options)) = app.battle.pending_upgrade() {
        let s = &app.battle.stacks[i];
        let (w, h) = (420.0, 40.0 + 3.0 * 34.0 + 34.0);
        let (x, y) = (475.0 - w / 2.0, 330.0 - h / 2.0);
        draw_rectangle(x, y, w, h, Color::new(0.05, 0.06, 0.1, 0.95));
        draw_rectangle_lines(x, y, w, h, 3.0, YELLOW);
        text_centered(&format!("{} reached level {}!", s.kind.name, s.level), x + w / 2.0, y + 32.0, 26, YELLOW);
        for (k, o) in options.iter().enumerate() {
            text_at(&format!("Press {}:  {}", k + 1, o.label()), x + 40.0, y + 76.0 + k as f32 * 34.0, 24.0, WHITE);
        }
        text_centered("The battle waits for your choice", x + w / 2.0, y + h - 14.0, 17, GRAY);
    }
    let hints = if app.placing {
        "Click a unit, then a blue hex (swap with a unit there)   Enter / Space: start   L: level   R: new battle   V: 2D/3D   F: fullscreen   Esc: quit"
    } else if app.human {
        "Click: move / attack   Right click: unit info   Space: pass   L: level   H: watch AI   R: new battle   V: 2D/3D   F: fullscreen   Esc: quit"
    } else {
        "Space: play/pause   Right/N: step   Up/Down: speed   H: play yourself   R: new battle   V: 2D/3D   F: fullscreen   Esc: quit"
    };
    let hints = if app.encounter { hints.replace("L: level   ", "").replace("R: new battle   ", "") } else { hints.to_owned() };
    text_at(&hints, 20.0, L_H - 14.0, 20.0, Color::new(0.5, 0.55, 0.62, 1.0));
}

fn window_conf() -> Conf {
    Conf {
        window_title: "HoMM".to_owned(),
        window_width: 1920,
        window_height: 1080,
        window_resizable: true,
        sample_count: 4,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let screenshot: Option<(String, usize)> = args
        .iter()
        .position(|a| a == "--screenshot")
        .and_then(|i| {
            let path = args.get(i + 1)?.clone();
            let steps = args.get(i + 2).and_then(|n| n.parse().ok()).unwrap_or(10);
            Some((path, steps))
        });

    let hover = args.iter().position(|a| a == "--hover").and_then(|i| {
        let col = args.get(i + 1)?.parse().ok()?;
        let row = args.get(i + 2)?.parse().ok()?;
        Some(Hex::new(col, row))
    });

    let path = records_path();
    let mut records = if screenshot.is_some() { Records::default() } else { Records::load(&path) };
    // Без параметров игра открывается на карте приключений; --battle — сразу бой, --map для скриншота карты.
    let on_map = args.iter().any(|a| a == "--map") || (screenshot.is_none() && !args.iter().any(|a| a == "--battle"));
    let mut diff = if on_map {
        Difficulty::idle()
    } else if screenshot.is_some() {
        Difficulty::computed_now(4)
    } else {
        Difficulty::start()
    };
    let mut app = App::new(1);
    if let Some((_, steps)) = &screenshot {
        // скриншот без ходов показывает расстановку, иначе бой
        app.placing = *steps == 0;
        for _ in 0..*steps {
            app.step();
        }
    }
    app.hover_override = hover;

    let mut adventure = on_map.then(|| mapview::MapView::new(1));
    // Клетка карты, за которую сейчас идёт бой.
    let mut fight_for: Option<(usize, usize)> = None;

    let mut frame = 0u32;
    let mut fullscreen = false;
    loop {
        let frame_start = std::time::Instant::now();
        if fight_for.is_none() {
            if let Some(view) = adventure.as_mut() {
                if is_key_pressed(KeyCode::Escape) {
                    break;
                }
                if is_key_pressed(KeyCode::F) {
                    fullscreen = !fullscreen;
                    set_fullscreen(fullscreen);
                }
                let dt = if screenshot.is_some() { 1.0 / 60.0 } else { get_frame_time() };
                if let mapview::Event::Fight { target, seed, army, foe, count } = view.update(dt) {
                    app = App::encounter(seed, &army, foe, count);
                    fight_for = Some(target);
                    continue;
                }
                SCALE_BITS.store(fit_scale().to_bits(), Ordering::Relaxed);
                set_default_camera();
                draw_background();
                set_camera(&world_camera());
                view.draw();
                frame += 1;
                if let Some((path, _)) = &screenshot {
                    if frame == 10 {
                        get_screen_data().export_png(path);
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_micros(16_000).saturating_sub(frame_start.elapsed()));
                next_frame().await;
                continue;
            }
        }
        if let Some(target) = fight_for {
            if app.battle.outcome() != Outcome::Ongoing && is_key_pressed(KeyCode::Enter) {
                if let Some(view) = adventure.as_mut() {
                    let won = app.battle.outcome() == Outcome::Winner(Side::Attacker);
                    view.finish_fight(target, won, scenarios::attacker_survivors(&app.battle));
                }
                fight_for = None;
                continue;
            }
        }
        if is_key_pressed(KeyCode::H) {
            app.human = !app.human;
            app.timer = 0.0;
            app.placing = false;
            app.selected = None;
            app.message = start_message(app.human).to_owned();
        }
        if app.human && app.placing {
            if is_mouse_button_pressed(MouseButton::Left) {
                if let Some(hex) = app.hovered() {
                    app.place_click(hex);
                }
            }
            if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
                app.start_battle();
            }
        } else if app.human {
            if app.battle.pending_upgrade().is_some() {
                for (index, key) in [KeyCode::Key1, KeyCode::Key2, KeyCode::Key3].into_iter().enumerate() {
                    if is_key_pressed(key) {
                        let _ = app.battle.apply(Action::Choose { index });
                    }
                }
            } else if app.player_turn().is_some() {
                if is_mouse_button_pressed(MouseButton::Left) {
                    if let Some(action) = app.preview() {
                        app.do_action(action);
                    }
                }
                if is_key_pressed(KeyCode::Space) {
                    app.do_action(Action::Pass);
                }
            }
        } else {
            if is_key_pressed(KeyCode::Space) {
                app.paused = !app.paused;
            }
            if is_key_pressed(KeyCode::Right) || is_key_pressed(KeyCode::N) {
                app.paused = true;
                app.step();
            }
        }
        diff.poll();
        if app.human && !app.encounter && app.moved && !app.recorded && app.battle.outcome() != Outcome::Ongoing {
            if let Some(level) = diff.achieved(&app.battle) {
                app.recorded = true;
                if records.update(SCENARIO, level) {
                    app.new_best = true;
                    if screenshot.is_none() {
                        let _ = records.save(&path);
                    }
                }
            }
        }
        if is_key_pressed(KeyCode::F) {
            fullscreen = !fullscreen;
            set_fullscreen(fullscreen);
        }
        if is_key_pressed(KeyCode::V) {
            app.view3d = !app.view3d;
        }
        if is_key_pressed(KeyCode::L) && !app.moved && !app.encounter {
            diff.next_level();
        }
        if is_key_pressed(KeyCode::Up) {
            app.speed = (app.speed * 2.0).min(32.0);
        }
        if is_key_pressed(KeyCode::Down) {
            app.speed = (app.speed / 2.0).max(0.25);
        }
        if is_key_pressed(KeyCode::R) && !app.encounter {
            let (speed, human) = (app.speed, app.human);
            app = App::new(app.seed + 1);
            app.speed = speed;
            app.human = human;
            app.placing = human;
            app.message = if human { PLACE_MESSAGE } else { start_message(human) }.to_owned();
        }
        if is_key_pressed(KeyCode::Escape) {
            break;
        }

        // В режиме скриншота время идёт фиксированными кадрами: результат повторяем.
        let dt = if screenshot.is_some() { 1.0 / 60.0 } else { get_frame_time() };
        app.update(dt);

        SCALE_BITS.store(fit_scale().to_bits(), Ordering::Relaxed);
        clear_background(Color::new(0.05, 0.06, 0.08, 1.0)); // очищает и буфер глубины для 3D
        set_default_camera();
        draw_background();
        if app.view3d {
            view3d::draw_scene(&app);
            set_camera(&world_camera());
            view3d::draw_overlay(&app);
        } else {
            set_camera(&world_camera());
            draw_frame();
            draw_board(&app);
            draw_stacks(&app);
            draw_effects(&app);
            draw_preview(&app);
            draw_floats(&app);
        }
        draw_hud(&app, &diff, &records);
        if fight_for.is_some() && app.battle.outcome() != Outcome::Ongoing {
            text_centered("Enter: return to the map", L_W / 2.0, L_H - 12.0, 24, YELLOW);
        }

        frame += 1;
        if let Some((path, _)) = &screenshot {
            if frame == 45 {
                get_screen_data().export_png(path);
                break;
            }
        }
        // игра ждёт игрока: перерисовка вполсилы, чтобы процессор не гудел впустую
        let waiting = app.placing || app.battle.pending_upgrade().is_some() || app.player_turn().is_some();
        let target = std::time::Duration::from_micros(if waiting { 33_000 } else { 16_000 });
        if let Some(rest) = target.checked_sub(frame_start.elapsed()) {
            std::thread::sleep(rest);
        }
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_melt_with_losses_and_stay_on_the_base() {
        // пороги: больше 2/3 — три, больше 1/3 — две, иначе одна; не больше числа существ
        let counts: Vec<usize> = [30, 21, 20, 11, 10, 1].iter().map(|&c| figure_count(c, 30)).collect();
        assert_eq!(counts, [3, 3, 2, 2, 1, 1]);
        assert_eq!(figure_count(1, 1), 1);
        assert_eq!(figure_count(2, 4), 2);
        for n in 1..=3 {
            let (zoom, offsets) = figure_group(n);
            assert_eq!(offsets.len(), n);
            assert!(zoom <= EMBLEM_ZOOM);
            assert!(offsets.windows(2).all(|w| w[0].y <= w[1].y), "дальние рисуются первыми");
            assert!(offsets.iter().all(|o| o.x.abs() <= BASE_RX - 6.0), "фигурки в пределах подставки");
        }
    }

    #[test]
    fn placing_moves_a_unit_into_the_blue_zone_and_the_battle_waits() {
        let mut app = App::new(1);
        assert!(app.placing && app.player_turn().is_none());
        let from = app.battle.stacks[0].pos;
        let target = (0..11)
            .map(|row| Hex::new(1, row))
            .find(|h| app.battle.stack_at(*h).is_none() && !app.battle.is_obstacle(*h))
            .expect("в зоне есть свободный гекс");
        app.place_click(from); // выбрали
        assert_eq!(app.selected, Some(0));
        app.place_click(target); // поставили
        assert_eq!((app.selected, app.battle.stacks[0].pos, app.plan[0].pos), (None, target, target));
        assert_eq!(app.shown[0], center(target));
        // клик вне зоны ничего не двигает и снимает выбор
        app.place_click(target);
        app.place_click(Hex::new(8, 5));
        assert_eq!((app.selected, app.battle.stacks[0].pos), (None, target));
        // пока идёт расстановка, ИИ не ходит
        let losses = app.battle.loss_value(Side::Defender);
        app.update(10.0);
        assert_eq!((app.battle.round, app.battle.loss_value(Side::Defender)), (0, losses)); // бой стоит на предбоевом ходе разведчика
        assert!(app.battle.stacks.iter().filter(|s| s.side == Side::Defender).all(|s| s.pos == app.plan[app.battle.stacks.iter().position(|t| std::ptr::eq(t, s)).unwrap()].pos));
        app.start_battle();
        assert!(!app.placing);
    }

    #[test]
    fn enemy_units_cannot_be_picked_but_own_ambush_can_while_placing() {
        let mut app = App::new(1);
        let enemy = app.battle.stacks.iter().position(|s| s.side == Side::Defender).unwrap();
        app.place_click(app.battle.stacks[enemy].pos);
        assert_eq!(app.selected, None);
        let ambush = app.battle.stacks.iter().position(|s| s.side == Side::Attacker && s.hidden).unwrap();
        app.place_click(app.battle.stacks[ambush].pos);
        assert_eq!(app.selected, Some(ambush));
    }

    #[test]
    fn default_level_is_average_and_levels_cycle() {
        assert_eq!(LEVELS[DEFAULT_LEVEL].name, "Average");
        let mut d = Difficulty { level: DEFAULT_LEVEL, optimum: Some(1000.0), rx: None };
        for _ in 0..LEVELS.len() {
            d.next_level();
        }
        assert_eq!(d.level, DEFAULT_LEVEL);
    }

    #[test]
    fn limit_follows_the_chosen_level() {
        let app = App::new(1);
        let mut d = Difficulty { level: 0, optimum: Some(1000.0), rx: None };
        let strict = d.limit(&app.battle).unwrap();
        d.level = 2;
        assert!(d.limit(&app.battle).unwrap() > strict);
        d.optimum = None;
        assert!(d.limit(&app.battle).is_none() && d.achieved(&app.battle).is_none());
    }

    #[test]
    fn achievement_text_names_the_level_passed() {
        let (chosen, harder, easier) = (2, 0, 3);
        assert!(achievement_text(Some(chosen), chosen, true, false).0.contains("AVERAGE"));
        assert!(achievement_text(Some(harder), chosen, true, false).0.contains("GOD"));
        assert!(achievement_text(Some(easier), chosen, true, false).0.contains("not met"));
        assert!(achievement_text(None, chosen, true, false).0.contains("not won"));
        assert!(achievement_text(Some(0), chosen, false, false).0.contains("Computing"));
        assert!(achievement_text(Some(chosen), chosen, true, true).0.contains("NEW BEST"));
        assert!(!achievement_text(Some(chosen), chosen, true, false).0.contains("NEW BEST"));
    }

    #[test]
    fn damaging_actions_queue_effects_that_then_expire() {
        let mut app = App::new(1);
        // ИИ играет, пока кто-нибудь не получит урон
        let mut hurt = None;
        for _ in 0..40 {
            app.step();
            hurt = (0..app.battle.stacks.len()).find(|&i| app.hit[i] < 0.0);
            if hurt.is_some() {
                break;
            }
        }
        let i = hurt.expect("за 40 ходов никто не пострадал");
        assert!(app.sparks.iter().any(|s| s.owner == i), "нет искр у пострадавшего");
        assert!(app.sparks.iter().all(|s| s.age <= 0.0), "искры стартуют не позже удара");
        for _ in 0..200 {
            app.update(0.02);
        }
        assert!(app.sparks.is_empty() && app.arrows.is_empty());
        assert!(app.hit[i] >= fx::HIT_TIME, "дрожь должна закончиться");
        if !app.battle.stacks[i].is_alive() {
            assert!(app.fade[i] >= fx::FADE_TIME, "погибший должен исчезнуть");
        }
    }
}
