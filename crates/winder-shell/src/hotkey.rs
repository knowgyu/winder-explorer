//! 실행 단축키 켜기 · 끄기 · 상태 (C-18 LaunchHotkey, LC-11, BR-F-40 ~ BR-F-46, NFR-14).
//!
//! 판단은 모두 `winder_core::hotkey` 엔진 (`enable` · `disable` · `status` · `startup_notice`) 이 하고, 여기는
//! 실제 포트 ([`HkcuRegistry`] · [`ProcessAgent`]) 와 현재 exe 경로 · 시각을 묶는다. 화면 계층은
//! `Effect::ApplyHotkey` 를 받으면 [`LaunchHotkey::apply`] 를 부르고 결과를 `Command::HotkeyToggled` 로
//! 돌려준다. `--hotkey-off` (BR-F-46) = `LaunchHotkey::for_current_exe()?.disable()`.

use winder_core::error::AppResult;
use winder_core::hotkey::{
    HotkeyCombo, HotkeyStatus, NoticeDismissal, disable, enable, load_dismissals, save_dismissal,
    startup_notice, status,
};
use winder_core::state::NoticeKind;

use crate::agent::ProcessAgent;
use crate::boundary::guard;
use crate::registry::HkcuRegistry;
use crate::system;

/// 실행 단축키 실제 구현 묶음.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchHotkey {
    registry: HkcuRegistry,
    agent: ProcessAgent,
    exe: String,
}

impl LaunchHotkey {
    /// 실제 HKCU · 실제 상주 프로세스 · 현재 exe.
    pub fn for_current_exe() -> AppResult<Self> {
        let exe = system::exe_path()?;
        Ok(Self::new(
            HkcuRegistry::new(),
            ProcessAgent::for_current_exe()?,
            exe.display().to_string(),
        ))
    }

    /// 포트를 지정해 만든다 (시험: 시험 키 · 시험 인스턴스).
    pub fn new(registry: HkcuRegistry, agent: ProcessAgent, exe: String) -> Self {
        Self {
            registry,
            agent,
            exe,
        }
    }

    /// 현재 exe 경로 (Run 값 비교 기준).
    pub fn exe(&self) -> &str {
        &self.exe
    }

    /// 켜기 · 조합 변경 (BR-F-41). `HotkeyTaken` 이면 Run 값은 쓰지 않았다.
    pub fn enable(&mut self, combo: HotkeyCombo) -> AppResult<HotkeyStatus> {
        let Self {
            registry,
            agent,
            exe,
        } = self;
        guard("실행 단축키 켜기", || {
            enable(registry, agent, combo, exe, system::now_ms())
        })
    }

    /// 끄기 (BR-F-42 · 46). `ChangedByOther` = 다른 프로그램이 바꾼 값이라 건드리지 않음 (안내 필요).
    pub fn disable(&mut self) -> AppResult<HotkeyStatus> {
        let Self {
            registry,
            agent,
            exe,
        } = self;
        guard("실행 단축키 끄기", || disable(registry, agent, exe))
    }

    /// `Effect::ApplyHotkey` 실행: `Some` = 켜기 · 조합 변경, `None` = 끄기.
    pub fn apply(&mut self, combo: Option<HotkeyCombo>) -> AppResult<HotkeyStatus> {
        match combo {
            Some(combo) => self.enable(combo),
            None => self.disable(),
        }
    }

    /// 상태 진단 (BR-F-43).
    pub fn status(&self) -> AppResult<HotkeyStatus> {
        guard("실행 단축키 상태", || {
            status(&self.registry, &self.agent, &self.exe)
        })
    }

    /// 시작 시 경로 불일치 안내 (BR-F-44, 첫 프레임 뒤): 닫은 적 없는 쌍이면 배너 종류.
    pub fn startup_notice(&self) -> AppResult<Option<NoticeKind>> {
        let current = self.status()?;
        let dismissed = guard("닫은 안내 읽기", || load_dismissals(&self.registry))?;
        Ok(startup_notice(&current, &dismissed))
    }

    /// 닫은 경로 불일치 안내 쌍 저장 (`Effect::SaveNoticeDismissal`).
    pub fn save_dismissal(&mut self, dismissal: &NoticeDismissal) -> AppResult<()> {
        let registry = &mut self.registry;
        guard("닫은 안내 저장", || {
            save_dismissal(registry, dismissal)
        })
    }
}
