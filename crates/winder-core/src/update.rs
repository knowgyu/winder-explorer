//! 자동 업데이트 판단 (U20, FR-63 ~ 66): 버전 비교 · 업데이트 정보 파일 해석 · 확인 주기. 순수 계산.
//!
//! - 업데이트 정보 = 공개 저장소 최신 Release 의 고정 이름 파일 [`MANIFEST_NAME`] (`key=value` 줄):
//!   `version=0.4.1`, `file=winder-v0.4.1-x64.exe`, `sha256=<64자 소문자 16진수>`
//! - 받기 · 교체는 `winder-shell::updater`, 알림 배너는 `NoticeKind::UpdateReady`

use std::fmt;

/// 공개 저장소 (Release 를 받는 곳).
pub const REPO: &str = "knowgyu/winder-explorer";
/// 업데이트 정보 파일 이름 (Release 첨부, 버전마다 같은 이름).
pub const MANIFEST_NAME: &str = "winder-update.txt";
/// 확인 주기 (초): 2시간 (창을 오래 열어 둬도 그 안에서 다시 확인).
pub const CHECK_INTERVAL_SECS: u64 = 2 * 60 * 60;
/// 확인하는 시간대 (현지 시각, 시작 시 이상 · 끝 시 미만): 08:00 ~ 17:59.
pub const CHECK_HOURS: std::ops::Range<u32> = 8..18;
/// 받을 실행 파일 상한 (바이트).
pub const MAX_EXE_BYTES: usize = 64 * 1024 * 1024;
/// 업데이트 정보 파일 상한 (바이트).
pub const MAX_MANIFEST_BYTES: usize = 4 * 1024;

/// `주.부.수` 버전.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    /// 주 번호.
    pub major: u32,
    /// 부 번호.
    pub minor: u32,
    /// 수 번호.
    pub patch: u32,
}

impl Version {
    /// `0.4.1` · `v0.4.1` 해석 (앞뒤 공백 허용, 그 밖은 `None`).
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        let value = value.strip_prefix('v').unwrap_or(value);
        let mut parts = value.split('.');
        let mut next = || -> Option<u32> {
            let part = parts.next()?;
            if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) || part.len() > 9 {
                return None;
            }
            part.parse().ok()
        };
        let version = Self {
            major: next()?,
            minor: next()?,
            patch: next()?,
        };
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// 업데이트 정보.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// 새 버전.
    pub version: Version,
    /// Release 첨부 실행 파일 이름.
    pub file: String,
    /// 실행 파일 SHA-256 (소문자 16진수 64자).
    pub sha256: String,
}

impl Manifest {
    /// `key=value` 줄 해석. 필수 3개가 모두 있고 값이 올바를 때만 `Some` (모르는 키 · 빈 줄 · `#` 줄 무시).
    pub fn parse(text: &str) -> Option<Self> {
        let mut version = None;
        let mut file = None;
        let mut sha256 = None;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "version" => version = Version::parse(value),
                "file" if is_safe_file_name(value) => file = Some(value.to_owned()),
                "sha256" if is_sha256(value) => sha256 = Some(value.to_ascii_lowercase()),
                _ => {}
            }
        }
        Some(Self {
            version: version?,
            file: file?,
            sha256: sha256?,
        })
    }

    /// 파일 내용 (Release 작업이 쓰는 형식과 같음).
    pub fn to_text(&self) -> String {
        format!(
            "version={}\nfile={}\nsha256={}\n",
            self.version, self.file, self.sha256
        )
    }

    /// 실행 파일 받을 주소.
    pub fn asset_url(&self) -> String {
        format!(
            "https://github.com/{REPO}/releases/download/v{}/{}",
            self.version, self.file
        )
    }
}

/// 최신 Release 페이지 주소. 리디렉션 (`Location: .../releases/tag/v0.4.2`) 만 읽어 태그를 얻는다.
/// API 와 달리 IP 당 호출 한도가 없어 여러 사람이 같은 IP 를 쓰는 곳에서도 막히지 않는다.
pub fn latest_release_page_url() -> String {
    format!("https://github.com/{REPO}/releases/latest")
}

/// 리디렉션 주소 (`https://github.com/<repo>/releases/tag/v0.4.2`) 에서 버전 (형식이 다르면 `None`).
pub fn tag_from_location(location: &str) -> Option<Version> {
    let marker = "/releases/tag/";
    let rest = &location[location.find(marker)? + marker.len()..];
    let end = rest.find(['?', '#', '/']).unwrap_or(rest.len());
    Version::parse(&rest[..end])
}

/// 최신 Release 조회 주소 (GitHub API, 리디렉션을 읽지 못했을 때 대안). `releases/latest/download/...` 는
/// 캐시 때문에 이전 버전을 가리킬 수 있어 태그를 먼저 확인한다.
pub fn latest_release_api_url() -> String {
    format!("https://api.github.com/repos/{REPO}/releases/latest")
}

/// API 응답 JSON 에서 `"tag_name": "v0.4.1"` 를 찾아 버전으로 (형식이 다르면 `None`).
pub fn tag_from_release_json(json: &str) -> Option<Version> {
    let at = json.find("\"tag_name\"")? + "\"tag_name\"".len();
    let rest = json[at..]
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?;
    Version::parse(&rest[..rest.find('"')?])
}

/// 해당 버전의 업데이트 정보 파일 주소.
pub fn manifest_url(version: Version) -> String {
    format!("https://github.com/{REPO}/releases/download/v{version}/{MANIFEST_NAME}")
}

/// `current` 보다 새 버전인지 (현재 버전을 읽지 못하면 `false`).
pub fn is_newer(current: &str, candidate: Version) -> bool {
    Version::parse(current).is_some_and(|current| candidate > current)
}

/// 확인할 때인지: 확인 시간대 ([`CHECK_HOURS`], `local_hour` = 현지 시) 안이고, 마지막 확인이 없거나 주기가
/// 지났거나 시계가 거꾸로 감.
pub fn check_due(last_check_secs: Option<u64>, now_secs: u64, local_hour: u32) -> bool {
    if !CHECK_HOURS.contains(&local_hour) {
        return false;
    }
    match last_check_secs {
        None => true,
        Some(last) => now_secs < last || now_secs - last >= CHECK_INTERVAL_SECS,
    }
}

/// 받아 둔 업데이트 기록 (업데이트 폴더 `pending.txt`): 어떤 exe 를 무엇으로 바꿀지.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    /// 받아 둔 버전 정보.
    pub manifest: Manifest,
    /// 받은 프로세스의 exe 전체 경로 (이 exe 가 시작할 때만 교체).
    pub exe: String,
}

impl Pending {
    /// 파일 내용.
    pub fn to_text(&self) -> String {
        format!("{}exe={}\n", self.manifest.to_text(), self.exe)
    }

    /// 해석 (`exe=` 줄 필수).
    pub fn parse(text: &str) -> Option<Self> {
        let manifest = Manifest::parse(text)?;
        let exe = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix("exe="))
            .map(str::trim)
            .find(|value| !value.is_empty())?
            .to_owned();
        Some(Self { manifest, exe })
    }
}

/// Release 첨부 이름에 쓸 수 있는 글자만 (경로 구분자 · `..` 막기).
fn is_safe_file_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && !value.starts_with('.')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'_')
        && value.to_ascii_lowercase().ends_with(".exe")
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}
