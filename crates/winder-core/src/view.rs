//! pane 보기 상태 · 표시 옵션 (C-03 · C-23 순수 부분, BR-N-18 ~ 26, P-09).
//!
//! 보기 모드 · 정렬 · 그룹은 pane 단위 (설계 Q5-A). 기본 보기에 적용 · 되읽기는 화면 계층이 하고
//! 여기는 값 모양 · 기본값 · 열이 없는 폴더의 대체 규칙 (BR-N-20) 만 둔다.

use crate::strings::{StrKey, text, text_with};

/// 아주 큰 아이콘 크기 (Ctrl+Shift+1).
pub const ICON_EXTRA_LARGE: u16 = 256;
/// 큰 아이콘 크기 (Ctrl+Shift+2).
pub const ICON_LARGE: u16 = 96;
/// 보통 아이콘 크기 (Ctrl+Shift+3).
pub const ICON_MEDIUM: u16 = 48;
/// 작은 아이콘 크기 (Ctrl+Shift+4).
pub const ICON_SMALL: u16 = 16;

/// 보기 모드 (탐색기 8종, BR-N-22) + U4 칼럼뷰 (9번째, BR-C-16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewMode {
    /// 아이콘 (표준 크기 256 · 96 · 48 · 16, Ctrl+마우스 휠로 바뀐 그 밖의 크기도 보존).
    Icons {
        /// 아이콘 픽셀 크기.
        size_px: u16,
    },
    /// 목록.
    List,
    /// 자세히.
    Details,
    /// 타일.
    Tiles,
    /// 내용.
    Content,
    /// 칼럼뷰 (U4, 기본 보기가 아닌 Winder 화면, Ctrl+Shift+9 · [보기] 9번째, BR-C-16).
    Column,
}

impl ViewMode {
    /// Ctrl+Shift+1 ~ 8 순서의 표준 8종.
    pub const STANDARD: [ViewMode; 8] = [
        ViewMode::Icons {
            size_px: ICON_EXTRA_LARGE,
        },
        ViewMode::Icons {
            size_px: ICON_LARGE,
        },
        ViewMode::Icons {
            size_px: ICON_MEDIUM,
        },
        ViewMode::Icons {
            size_px: ICON_SMALL,
        },
        ViewMode::List,
        ViewMode::Details,
        ViewMode::Tiles,
        ViewMode::Content,
    ];

    /// Ctrl+Shift+`n` (1 ~ 8) 의 보기 모드.
    pub fn standard(n: u8) -> Option<ViewMode> {
        usize::from(n)
            .checked_sub(1)
            .and_then(|i| Self::STANDARD.get(i).copied())
    }

    /// 메뉴 표시 이름 (BR-N-23).
    pub fn label(self) -> String {
        let key = match self {
            ViewMode::Icons {
                size_px: ICON_EXTRA_LARGE,
            } => StrKey::ViewExtraLargeIcons,
            ViewMode::Icons {
                size_px: ICON_LARGE,
            } => StrKey::ViewLargeIcons,
            ViewMode::Icons {
                size_px: ICON_MEDIUM,
            } => StrKey::ViewMediumIcons,
            ViewMode::Icons {
                size_px: ICON_SMALL,
            } => StrKey::ViewSmallIcons,
            ViewMode::Icons { size_px } => {
                return text_with(StrKey::ViewCustomIcons, &[&size_px.to_string()]);
            }
            ViewMode::List => StrKey::ViewList,
            ViewMode::Details => StrKey::ViewDetails,
            ViewMode::Tiles => StrKey::ViewTiles,
            ViewMode::Content => StrKey::ViewContent,
            ViewMode::Column => StrKey::ViewColumn,
        };
        text(key).to_owned()
    }
}

/// 정렬 · 그룹 기준 = 셸 속성 정식 이름 (BR-N-23). 기본 보기 열 머리글로 고른 다른 속성도 그대로 담는다.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SortKey(pub String);

impl SortKey {
    /// 이름 (`System.ItemNameDisplay`).
    pub const NAME: &'static str = "System.ItemNameDisplay";
    /// 수정한 날짜 (`System.DateModified`).
    pub const DATE_MODIFIED: &'static str = "System.DateModified";
    /// 유형 (`System.ItemTypeText`).
    pub const TYPE: &'static str = "System.ItemTypeText";
    /// 크기 (`System.Size`).
    pub const SIZE: &'static str = "System.Size";
    /// 명령 모음 드롭다운의 4가지 (BR-N-23 순서).
    pub const MENU: [&'static str; 4] = [Self::NAME, Self::DATE_MODIFIED, Self::TYPE, Self::SIZE];

    /// 속성 이름으로 만든다.
    pub fn new(property: impl Into<String>) -> Self {
        Self(property.into())
    }

    /// 이름 기준.
    pub fn name() -> Self {
        Self::new(Self::NAME)
    }

    /// 속성 이름.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 처음 고를 때 내림차순인지 (탐색기처럼 날짜 = 최근 먼저, 크기 = 큰 것 먼저).
    pub fn starts_descending(&self) -> bool {
        matches!(self.as_str(), Self::DATE_MODIFIED | Self::SIZE)
    }

    /// 명령 모음 4가지의 표시 이름. 그 밖의 속성은 `None` (화면 계층이 셸 속성 표시 이름을 쓴다).
    pub fn label(&self) -> Option<&'static str> {
        let key = match self.as_str() {
            Self::NAME => StrKey::SortName,
            Self::DATE_MODIFIED => StrKey::SortDateModified,
            Self::TYPE => StrKey::SortType,
            Self::SIZE => StrKey::SortSize,
            _ => return None,
        };
        Some(text(key))
    }
}

/// 정렬 (기본 = 이름 오름차순).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SortSpec {
    /// 기준 속성.
    pub key: SortKey,
    /// 내림차순.
    pub descending: bool,
}

impl Default for SortSpec {
    fn default() -> Self {
        Self {
            key: SortKey::name(),
            descending: false,
        }
    }
}

/// 그룹 (없음 = `Option::None`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GroupSpec {
    /// 기준 속성.
    pub key: SortKey,
    /// 내림차순.
    pub descending: bool,
}

/// pane 보기 상태 (BR-N-18). 새 pane 기본 = 자세히 · 이름 오름차순 · 그룹 없음 (U6 에서 마지막 사용값).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ViewState {
    /// 보기 모드.
    pub mode: ViewMode,
    /// 정렬.
    pub sort: SortSpec,
    /// 그룹.
    pub group: Option<GroupSpec>,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            mode: ViewMode::Details,
            sort: SortSpec::default(),
            group: None,
        }
    }
}

impl ViewState {
    /// 이 폴더에 적용할 값 (BR-N-20): 정렬 기준 열이 없으면 이름 오름차순, 그룹 기준 열이 없으면 그룹
    /// 없음. `has_column` = 그 폴더 보기에 이 속성 열이 있는지 (화면 계층이 기본 보기에서 확인). pane 값은
    /// 바꾸지 않는다 (다른 폴더에서 다시 적용).
    pub fn for_folder(&self, has_column: impl Fn(&SortKey) -> bool) -> ViewState {
        let sort = if has_column(&self.sort.key) {
            self.sort.clone()
        } else {
            SortSpec::default()
        };
        let group = self.group.clone().filter(|g| has_column(&g.key));
        ViewState {
            mode: self.mode,
            sort,
            group,
        }
    }
}

/// 표시 옵션 = Windows 전역 설정의 사본 (설계 Q6-A, BR-N-25 · 26). 창 공통 1개.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DisplayOptions {
    /// 숨긴 항목 표시.
    pub show_hidden: bool,
    /// 파일 확장명 표시.
    pub show_extensions: bool,
    /// 보호된 운영 체제 파일 표시 (읽기만, 토글 없음).
    pub show_protected_os: bool,
}

impl DisplayOptions {
    /// 토글 대상 값.
    pub fn get(&self, option: DisplayOption) -> bool {
        match option {
            DisplayOption::Hidden => self.show_hidden,
            DisplayOption::Extensions => self.show_extensions,
        }
    }
}

/// 토글 대상 표시 옵션 (BR-N-25).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DisplayOption {
    /// 숨긴 항목.
    Hidden,
    /// 파일 확장명.
    Extensions,
}

impl DisplayOption {
    /// 토글 대상 2가지.
    pub const ALL: [DisplayOption; 2] = [DisplayOption::Hidden, DisplayOption::Extensions];

    /// 메뉴 표시 이름.
    pub fn label(self) -> &'static str {
        text(match self {
            DisplayOption::Hidden => StrKey::DisplayHidden,
            DisplayOption::Extensions => StrKey::DisplayExtensions,
        })
    }
}
