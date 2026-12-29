//! Mide cuánto tarda en detenerse la mesa y cuánto rueda la blanca después del primer choque.
use game::{Game, LEVELS};
use glam::DVec2;

fn main() {
    for l in 0..LEVELS.len() {
        for power in [0.2, 0.4, 0.7] {
            let (mut secs, mut roll, mut n, mut worst) = (0.0, 0.0, 0.0, 0.0f64);
            for k in 0..720 {
                let mut g = Game::new(l);
                g.shoot(DVec2::from_angle(k as f64 * std::f64::consts::TAU / 720.0), power, 0.0, 0.0);
                let (mut hit, mut t, mut d) = (false, 0.0, 0.0);
                while !g.ready() && !g.won() {
                    let p = g.world.balls[0].pos;
                    hit |= g.step().ball_hit > 0.0;
                    if hit && g.world.balls[0].on_table {
                        d += p.distance(g.world.balls[0].pos);
                    }
                    t += physics::DT;
                }
                if hit {
                    secs += t;
                    roll += d;
                    n += 1.0;
                    worst = worst.max(t);
                }
            }
            println!("nivel {} fuerza {power}: {:.1} s (máx {worst:.1}), blanca {:.2} m tras chocar", l + 1, secs / n, roll / n);
        }
    }
}
