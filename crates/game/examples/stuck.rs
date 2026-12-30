//! Juega tiros al azar encadenados y avisa si alguno no termina.
use game::{Game, LEVELS};
use glam::DVec2;

fn main() {
    let n: usize = std::env::args().nth(1).map_or(3000, |a| a.parse().unwrap());
    let mut seed = 1u64;
    let mut rnd = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    for l in std::env::args().nth(2).map_or(0..LEVELS.len(), |a| { let l: usize = a.parse().unwrap(); l - 1..l }) {
        let (mut bad, mut worst) = (0, 0);
        let mut g = Game::new(l);
        for k in 0..n {
            if g.won() || k % 25 == 0 {
                g = Game::new(l);
            }
            let shot = (rnd() * 6.2832, 0.05 + rnd() * 0.95, rnd() * 2.0 - 1.0, rnd() * 2.0 - 1.0);
            g.shoot(DVec2::from_angle(shot.0), shot.1, shot.2, shot.3);
            let mut steps = 0;
            while !g.ready() && !g.won() {
                g.step();
                steps += 1;
                if steps == 240 * 25 {
                    bad += 1;
                    if bad == 1 {
                        for (i, b) in g.world.balls.iter().enumerate().filter(|(_, b)| b.on_table) {
                            println!("    bola {i} pos {:.3} vel {:.4} giro {:.3} aire {}", b.pos, b.vel, b.spin, b.air);
                        }
                    }
                    if std::env::var("TRACE").is_ok() {
                        for _ in 0..12 {
                            let mut ev = vec![];
                            g.world.step(&mut ev);
                            println!("    {} choques {:?}", ev.len(), ev.last());
                            for b in g.world.balls.iter().filter(|b| b.moving()) {
                                println!("      {:.6} vel {:.5}", b.pos, b.vel);
                            }
                        }
                        return;
                    }
                    g = Game::new(l);
                    break;
                }
            }
            worst = worst.max(steps);
        }
        println!("{:2}. {:15} {bad} de {n} no terminan, el más largo {:.1} s", l + 1, LEVELS[l].name, worst as f64 / 240.0);
    }
}
