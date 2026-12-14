//! How deterministic is a boolean, really?
//!
//! Same intent, micro-jittered inputs. If the success rate is below 100 %, a CSG
//! kernel is a *stochastic component* and your build pipeline needs a retry loop,
//! not a `?`.
//!
//! Run: `cargo run --release --example jitter_probe`
use monstertruck::modeling::*;
use monstertruck_lab::parts;

/// Deterministic LCG so the experiment reproduces.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn sym(&mut self, amp: f64) -> f64 {
        (self.next() * 2.0 - 1.0) * amp
    }
}

fn outcome(part: &Solid, tool: &Solid, tol: f64) -> &'static str {
    match monstertruck::solid::and(part, tool, tol) {
        Err(_) => "err",
        Ok(s) if s.boundaries().is_empty() => "empty",
        Ok(_) => "ok",
    }
}

fn main() {
    let part = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();

    println!("1. fixed geometry, tol sweep (is success a smooth function of tol?)");
    let tool = parts::through_hole_over(20.0, 3.0, 2.0, 0.0, 6.0, 16, 0.05);
    for tol in [1e-4, 2e-4, 5e-4, 1e-3, 2e-3, 5e-3, 1e-2] {
        println!("   tol={tol:<8e} -> {}", outcome(&part, &tool, tol));
    }

    println!("\n2. micro-jitter of tool placement, 24 trials each, tol = 1e-3");
    println!("   {:>9} {:>6} {:>8} {:>6} {:>9}", "amp(mm)", "ok", "empty", "err", "ok-rate");
    for amp in [0.0, 1e-9, 1e-6, 1e-4, 1e-3, 1e-2] {
        let mut rng = Rng(0xDEAD_BEEF);
        let (mut ok, mut empty, mut err) = (0, 0, 0);
        for _ in 0..24 {
            let t = parts::through_hole_over(
                20.0 + rng.sym(amp),
                3.0 + rng.sym(amp),
                2.0,
                0.0,
                6.0,
                16,
                0.05,
            );
            match outcome(&part, &t, 1e-3) {
                "ok" => ok += 1,
                "empty" => empty += 1,
                _ => err += 1,
            }
        }
        println!(
            "   {amp:>9e} {ok:>6} {empty:>8} {err:>6} {:>8.0} %",
            100.0 * ok as f64 / 24.0
        );
    }

    println!("\n3. the practical recipe: overshoot x tol search, widening budget");
    println!("   {:>7} {:>10} {:>12}", "budget", "built", "rate");
    let rungs = [1e-4, 5e-4, 1e-3, 2e-3];
    let overs = [0.05, 0.1, 0.5];
    for budget in [1usize, 2, 4, 8] {
        let mut rng = Rng(12345);
        let (mut built, trials) = (0, 20);
        for _ in 0..trials {
            let jy = rng.sym(1e-3);
            let jx = rng.sym(1e-3);
            let mut attempts = 0;
            let mut hit = false;
            'search: for &o in &overs {
                for &tol in &rungs {
                    if attempts >= budget {
                        break 'search;
                    }
                    attempts += 1;
                    let t = parts::through_hole_over(20.0 + jx, 3.0 + jy, 2.0, 0.0, 6.0, 16, o);
                    if outcome(&part, &t, tol) == "ok" {
                        hit = true;
                        break 'search;
                    }
                }
            }
            if hit {
                built += 1;
            }
        }
        println!("   {budget:>7} {built:>7}/{trials:<2} {:>10.0} %", 100.0 * built as f64 / trials as f64);
    }

    println!("\nReading: at amp = 0 the result is deterministic (one row of the map).");
    println!("At amp > 0, success depends on where the tool landed — so a part that");
    println!("builds is a *sample*, not a guarantee. Log the (overshoot, tol) that");
    println!("worked, and re-run the search if the geometry changes at all.");
}
