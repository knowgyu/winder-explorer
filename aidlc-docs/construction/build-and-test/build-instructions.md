# 빌드 안내서 (Build Instructions) - Winder

## 사전 조건 (Prerequisites)

| 항목 | 내용 |
| --- | --- |
| OS | Windows 11 22H2 (빌드 22621) 이상, x64 |
| 도구 | Rust 툴체인 = `rust-toolchain.toml` 고정 버전 (1.95.0, rustup 이 자동 설치), PowerShell 7 (`pwsh`) |
| 의존성 | `Cargo.lock` 고정 (`windows` crate · `proptest` (dev)). 새 crate 추가 없음 (U2 ~ U6) |
| 네트워크 | 첫 빌드 때 crates.io 다운로드만 |

## 빌드 단계 (Build Steps)

### 1. 의존성 설치

```powershell
rustup toolchain install
cargo fetch
```

### 2. 환경 구성

- 환경 변수 불필요. 시험 · 측정은 `%TEMP%` 아래 임시 폴더만 씀
- 측정 · 검증 모드는 사용자 설정 (`%APPDATA%\Winder`) 을 읽지도 쓰지도 않음

### 3. 모든 unit 빌드 (workspace 4 crate)

```powershell
cargo build --workspace
```

```powershell
cargo build --workspace --release
```

### 4. 빌드 성공 확인

- 산출물: `target\debug\winder.exe` (콘솔 하위 시스템, 검증 메뉴 포함), `target\release\winder.exe` (창 하위 시스템, portable 단일 exe)
- 경고 0 (`cargo clippy --workspace --all-targets -- -D warnings`)

## 문제 해결 (Troubleshooting)

### 의존성 오류로 빌드 실패

- `cargo fetch` 실패 = 네트워크 · 프록시 확인 후 다시 실행. `Cargo.lock` 을 지우지 않음

### 컴파일 오류로 빌드 실패

- 툴체인 버전 확인 (`cargo --version` = 1.95.0). 다른 버전이면 `rustup toolchain install`
- `link.exe` 없음 = Visual Studio Build Tools (C++ 데스크톱) 설치
