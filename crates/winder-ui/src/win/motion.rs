//! 짧은 화면 움직임 공통 부품 (마우스 올림 번짐 · 탭 줄).
//!
//! 규칙: 120 ~ 200 ms, 입력 판정은 늘 마지막 배치로 (움직임을 기다리지 않음), 끝나면 타이머를 끈다, Windows
//! "애니메이션 효과" 를 끄면 바로 끝 모습.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetTimer,
    SystemParametersInfoW,
};

/// 마우스 올림 번짐.
pub(crate) const HOVER: Duration = Duration::from_millis(120);
/// 자리 · 크기 바뀜.
pub(crate) const MOVE: Duration = Duration::from_millis(160);
/// 다시 그리기 간격 (ms).
const FRAME_MS: u32 = 15;

/// Windows "애니메이션 효과" 가 켜져 있는지.
pub(crate) fn enabled() -> bool {
    let mut enabled = windows::core::BOOL(0);
    // SAFETY: Windows가 지정한 BOOL 크기의 출력 버퍼.
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(std::ptr::from_mut(&mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && enabled.as_bool()
    }
}

/// 움직임 동안 다시 그릴 타이머를 켠다 (같은 번호 = 다시 시작). 끄기는 받는 창이 한다.
pub(crate) fn start_timer(hwnd: HWND, id: usize) -> bool {
    // SAFETY: 우리 창이 소유하는 짧은 반복 타이머.
    unsafe { SetTimer(Some(hwnd), id, FRAME_MS, None) != 0 }
}

/// 진행 (0 = 시작, 1 = 끝), 끝으로 갈수록 느려짐.
pub(crate) fn progress(since: Instant, now: Instant, length: Duration) -> f32 {
    let t = now.saturating_duration_since(since).as_secs_f32() / length.as_secs_f32();
    1.0 - (1.0 - t.min(1.0)).powi(3)
}

/// 두 값 사이.
pub(crate) fn between(from: i32, to: i32, t: f32) -> i32 {
    from + ((to - from) as f32 * t).round() as i32
}

/// 켜짐 · 꺼짐 사이를 오가는 값 (마우스 올림 1개). 도중에 뒤집으면 지금 값에서 이어 간다.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fade {
    from: f32,
    on: bool,
    since: Instant,
}

impl Fade {
    /// 꺼진 상태에서 켜지기 시작.
    pub(crate) fn rising(now: Instant) -> Self {
        Self {
            from: 0.0,
            on: true,
            since: now,
        }
    }

    pub(crate) fn turn(&mut self, on: bool, now: Instant) {
        if self.on != on {
            self.from = self.value(now);
            self.on = on;
            self.since = now;
        }
    }

    /// 지금 값 (0 ~ 1).
    pub(crate) fn value(&self, now: Instant) -> f32 {
        let to = if self.on { 1.0 } else { 0.0 };
        self.from + (to - self.from) * progress(self.since, now, HOVER)
    }

    /// 더 움직이지 않는지.
    pub(crate) fn settled(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) >= HOVER
    }

    /// 다 꺼져 버려도 되는지.
    pub(crate) fn gone(&self, now: Instant) -> bool {
        !self.on && self.settled(now)
    }
}

/// 마우스 올림 여러 개 (올라간 것은 켜지고 떠난 것은 꺼지며 함께 보임).
#[derive(Debug, Clone)]
pub(crate) struct Fades<K>(Vec<(K, Fade)>);

impl<K> Default for Fades<K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<K: PartialEq + Copy> Fades<K> {
    /// 지금 올라가 있는 것은 `on` 뿐. `animate` 가 거짓이면 바로 끝 모습.
    pub(crate) fn set(&mut self, on: &[K], now: Instant, animate: bool) {
        if !animate {
            self.0.clear();
        }
        // 이미 다 켜진 것으로 두려면 시작을 과거로.
        let since = if animate {
            now
        } else {
            now.checked_sub(HOVER).unwrap_or(now)
        };
        for (key, fade) in &mut self.0 {
            fade.turn(on.contains(key), now);
        }
        for key in on {
            if !self.0.iter().any(|(k, _)| k == key) {
                self.0.push((*key, Fade::rising(since)));
            }
        }
    }

    /// `key` 의 지금 값 (0 = 안 올라감).
    pub(crate) fn value(&self, key: K, now: Instant) -> f32 {
        self.0
            .iter()
            .find(|(k, _)| *k == key)
            .map_or(0.0, |(_, f)| f.value(now))
    }

    /// 꺼진 것을 버린다. 반환 = 아직 움직이는 것이 있음.
    pub(crate) fn tick(&mut self, now: Instant) -> bool {
        self.0.retain(|(_, f)| !f.gone(now));
        self.0.iter().any(|(_, f)| !f.settled(now))
    }

    /// 모두 잊는다 (번호의 뜻이 바뀜).
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_turned_midway_continues_from_where_it_is_and_ends() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut fade = Fade::rising(start);
        assert_eq!(fade.value(start), 0.0);
        let mid = fade.value(at(40));
        assert!(mid > 0.3 && mid < 1.0);
        fade.turn(false, at(40));
        assert!((fade.value(at(40)) - mid).abs() < 1e-6, "튀지 않음");
        assert!(!fade.gone(at(100)));
        assert_eq!(fade.value(at(160)), 0.0);
        assert!(fade.gone(at(160)));
    }

    #[test]
    fn fades_cross_over_stop_and_skip_when_animation_is_off() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut fades = Fades::default();
        fades.set(&[1], start, true);
        assert!(fades.tick(at(50)));
        fades.set(&[2], at(200), true);
        assert!(fades.value(1, at(230)) > 0.0 && fades.value(2, at(230)) > 0.0);
        assert!(!fades.tick(at(400)), "끝나면 타이머를 끌 수 있음");
        assert_eq!(
            (fades.value(1, at(400)), fades.value(2, at(400))),
            (0.0, 1.0)
        );
        fades.set(&[3], at(500), false);
        assert_eq!(
            (fades.value(2, at(500)), fades.value(3, at(500))),
            (0.0, 1.0)
        );
        assert!(!fades.tick(at(500)));
    }

    #[test]
    fn progress_never_leaves_the_range() {
        let start = Instant::now();
        assert_eq!(progress(start + MOVE, start, MOVE), 0.0);
        assert_eq!(progress(start, start + MOVE * 9, MOVE), 1.0);
        assert_eq!(between(10, -10, 1.0), -10);
    }
}
