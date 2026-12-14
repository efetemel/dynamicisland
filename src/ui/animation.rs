use crate::config::AnimationProfile;

#[derive(Debug, Clone)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
}

impl Spring {
    pub fn new(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, val: f32) {
        self.value = val;
        self.target = val;
        self.velocity = 0.0;
    }

    /// Advances the damped harmonic oscillator by `dt` seconds.
    /// Returns `true` while still in motion, `false` once settled.
    pub fn step(&mut self, dt: f32, stiffness: f32, damping: f32) -> bool {
        let dt = dt.clamp(0.001, 0.033);
        let displacement = self.value - self.target;
        let force = -stiffness * displacement - damping * self.velocity;
        self.velocity += force * dt;
        self.value += self.velocity * dt;

        if (self.value - self.target).abs() < 0.08 && self.velocity.abs() < 0.15 {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }

    /// Fine-grained spring step for 0.0..=1.0 normalized UI morphs (icons, color blends).
    pub fn step_unit(&mut self, dt: f32, stiffness: f32, damping: f32) -> bool {
        let dt = dt.clamp(0.001, 0.033);
        let displacement = self.value - self.target;
        let force = -stiffness * displacement - damping * self.velocity;
        self.velocity += force * dt;
        self.value += self.velocity * dt;

        if (self.value - self.target).abs() < 0.004 && self.velocity.abs() < 0.02 {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

#[derive(Debug, Clone)]
pub struct MetricTicker {
    pub prev: String,
    pub curr: String,
    pub t: f32,
}

impl MetricTicker {
    pub fn new() -> Self {
        Self {
            prev: String::new(),
            curr: String::new(),
            t: 1.0,
        }
    }

    pub fn update(&mut self, next: String, smooth: bool) -> bool {
        if self.curr.is_empty() || !smooth {
            self.prev = next.clone();
            self.curr = next;
            self.t = 1.0;
            return false;
        }
        if next != self.curr {
            self.prev = std::mem::replace(&mut self.curr, next);
            self.t = 0.0;
            return true;
        }
        false
    }

    pub fn step(&mut self, dt: f32) -> bool {
        if self.t < 1.0 {
            self.t = (self.t + dt * 4.2).min(1.0);
            self.t < 1.0
        } else {
            false
        }
    }
}

pub struct IslandAnimator {
    pub width: Spring,
    pub height: Spring,
    pub radius: Spring,
    pub y_offset: Spring,
    pub expand: Spring,       // 0.0 = pill, 1.0 = expanded
    pub visibility: Spring,   // 0.0 = hidden, 1.0 = visible
    pub tab_anim: Spring,     // 0.0 -> 1.0 on tab switch
    pub tab_dir: f32,         // -1.0 or +1.0
    pub eq_phase: f32,

    // Smooth bar & crisp value ticker transitions
    pub ram_pct_display: Spring,
    pub cpu_ticker: MetricTicker,
    pub ram_ticker: MetricTicker,
    pub down_ticker: MetricTicker,
    pub up_ticker: MetricTicker,
    pub clock_prev: String,
    pub clock_curr: String,
    pub clock_t: f32,
    pub lyrics_scroll: Spring,
    pub lyrics_morph: Spring, // 0.0 = normal media, 1.0 = spotify lyrics
    pub mic_mute_anim: Spring,   // 0.0 = mic active, 1.0 = mic muted
    pub theme_dark_anim: Spring, // 0.0 = light (sun), 1.0 = dark (moon)
    pub vol_mute_anim: Spring,   // 0.0 = sound on, 1.0 = sound muted
}

impl IslandAnimator {
    pub fn new(pill_w: f32, pill_h: f32, pill_r: f32, top_offset: f32) -> Self {
        Self {
            width: Spring::new(pill_w),
            height: Spring::new(pill_h),
            radius: Spring::new(pill_r),
            y_offset: Spring::new(top_offset),
            expand: Spring::new(0.0),
            visibility: Spring::new(1.0),
            tab_anim: Spring::new(1.0),
            tab_dir: 1.0,
            eq_phase: 0.0,
            ram_pct_display: Spring::new(0.0),
            cpu_ticker: MetricTicker::new(),
            ram_ticker: MetricTicker::new(),
            down_ticker: MetricTicker::new(),
            up_ticker: MetricTicker::new(),
            clock_prev: String::new(),
            clock_curr: String::new(),
            clock_t: 1.0,
            lyrics_scroll: Spring::new(0.0),
            lyrics_morph: Spring::new(0.0),
            mic_mute_anim: Spring::new(0.0),
            theme_dark_anim: Spring::new(1.0),
            vol_mute_anim: Spring::new(0.0),
        }
    }

    pub fn update_system_metrics(
        &mut self,
        cpu_str: String,
        ram_str: String,
        ram_pct: f32,
        down_str: String,
        up_str: String,
        smooth: bool,
    ) -> bool {
        let mut changed = false;
        if !smooth {
            self.ram_pct_display.snap(ram_pct);
        } else {
            if (self.ram_pct_display.value - ram_pct).abs() > 0.1 {
                changed = true;
            }
            self.ram_pct_display.set_target(ram_pct);
        }
        changed |= self.cpu_ticker.update(cpu_str, smooth);
        changed |= self.ram_ticker.update(ram_str, smooth);
        changed |= self.down_ticker.update(down_str, smooth);
        changed |= self.up_ticker.update(up_str, smooth);
        changed
    }

    pub fn update_clock(&mut self, now_str: String, smooth: bool) -> bool {
        if self.clock_curr.is_empty() || !smooth {
            self.clock_prev = now_str.clone();
            self.clock_curr = now_str;
            self.clock_t = 1.0;
            return false;
        }
        if now_str != self.clock_curr {
            self.clock_prev = std::mem::replace(&mut self.clock_curr, now_str);
            self.clock_t = 0.0;
            return true;
        }
        false
    }

    pub fn trigger_tab_switch(&mut self, direction: f32) {
        self.tab_dir = direction;
        self.tab_anim.snap(0.0);
        self.tab_anim.set_target(1.0);
    }

    pub fn step(&mut self, dt: f32, profile: AnimationProfile, speed: f32, eq_active: bool) -> bool {
        let (base_k, base_d) = profile.spring_params();
        let speed = speed.clamp(0.4, 2.5);
        let scaled_dt = dt * speed;

        let mut moving = false;
        moving |= self.width.step(scaled_dt, base_k, base_d);
        moving |= self.height.step(scaled_dt, base_k, base_d);
        moving |= self.radius.step(scaled_dt, base_k, base_d);
        moving |= self.y_offset.step(scaled_dt, base_k, base_d);
        moving |= self.expand.step_unit(scaled_dt, base_k * 1.15, base_d * 1.1);
        moving |= self.visibility.step_unit(scaled_dt, base_k * 1.1, base_d * 1.15);
        moving |= self.tab_anim.step_unit(scaled_dt, base_k * 1.35, base_d * 1.25);

        // Smooth RAM bar + crisp single-step metric tickers + lyrics scroll & morph
        moving |= self.ram_pct_display.step(scaled_dt, 150.0, 24.5);
        moving |= self.lyrics_scroll.step_unit(scaled_dt, 175.0, 26.5);
        moving |= self.lyrics_morph.step_unit(scaled_dt, base_k * 1.15, base_d * 1.15);
        moving |= self.mic_mute_anim.step_unit(scaled_dt, 310.0, 22.0);
        moving |= self.theme_dark_anim.step_unit(scaled_dt, 260.0, 21.0);
        moving |= self.vol_mute_anim.step_unit(scaled_dt, 310.0, 22.0);
        moving |= self.cpu_ticker.step(scaled_dt);
        moving |= self.ram_ticker.step(scaled_dt);
        moving |= self.down_ticker.step(scaled_dt);
        moving |= self.up_ticker.step(scaled_dt);

        if self.clock_t < 1.0 {
            self.clock_t = (self.clock_t + scaled_dt * 3.4).min(1.0);
            if self.clock_t < 1.0 {
                moving = true;
            }
        }

        if eq_active {
            self.eq_phase = (self.eq_phase + dt * 5.2) % (std::f32::consts::TAU);
            moving = true;
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_to_target() {
        let mut s = Spring::new(0.0);
        s.set_target(100.0);
        let (k, d) = AnimationProfile::Spring.spring_params();
        let mut settled = false;
        for _ in 0..300 {
            if !s.step(1.0 / 60.0, k, d) {
                settled = true;
                break;
            }
        }
        assert!(settled);
        assert!((s.value - 100.0).abs() < 0.001);
    }
}
