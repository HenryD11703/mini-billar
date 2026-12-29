//! Busca soluciones para confirmar que cada nivel se puede terminar.
use game::{Game, LEVELS};
use glam::DVec2;

fn main() {
    for l in 0..LEVELS.len() {
        let mut g = Game::new(l);
        while let Some(t) = g.target() {
            if g.score() > 12 {
                break;
            }
            let (mut best, mut pots, n) = (None::<(f64, Game)>, 0, 720 * 5 * 3);
            for k in 0..n {
                let mut s = g.clone();
                let dir = DVec2::from_angle((k % 720) as f64 * std::f64::consts::TAU / 720.0);
                let power = [0.2, 0.35, 0.5, 0.7, 1.0][k / 720 % 5];
                s.shoot(dir, power, 0.0, [-0.7, 0.0, 0.7][k / 3600]);
                while !s.ready() && !s.won() {
                    s.step();
                }
                let clean = s.penalties == g.penalties;
                let done = s.target() != Some(t);
                pots += (done && clean) as u32;
                let left = s.target().map_or(0, |x| 10 - x);
                let next = s.target().map_or(0.0, |x| s.world.balls[x].pos.distance(s.world.balls[0].pos));
                let v = left as f64 + next * 0.1 + (!clean as u8) as f64 * 5.0;
                if best.as_ref().is_none_or(|b| v < b.0) {
                    best = Some((v, s));
                }
            }
            println!("  bola {t}: entra en {:.1}% de {n} tiros", 100.0 * pots as f64 / n as f64);
            g = best.unwrap().1;
        }
        println!("{}: {} tiros, par {}, ganado: {}", LEVELS[l].name, g.score(), LEVELS[l].par, g.won());
    }
}
