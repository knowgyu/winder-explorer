# Application Design - 2 사이클 (minimal)

1 사이클 설계 (`application-design/` 의 components · component-methods · services · component-dependency) 는 유지한다. 2 사이클은 아래 컴포넌트를 추가 · 변경한다. 상세 메서드는 unit 별 Functional Design 에서 정한다.

## 1. 컴포넌트 변경

| ID | 컴포넌트 | crate | 변경 | 요구사항 |
|---|---|---|---|---|
| C2-01 | ColumnState (기존 `state/columns.rs`) | core | 열 경로 비교 · 다음 열 결정 규칙 수정 | FR-30 |
| C2-02 | AddressLayout (기존 `win/address.rs`, `layout.rs`) | ui | 크기 변경 · 경계 끌기 때 배치 · 다시 그리기 순서 수정 | FR-31 |
| C2-03 | AppIcon 리소스 (신규 `crates/winder-app/res/`, `build.rs`) | app | .ico 생성 · 리소스 포함, 창 클래스 아이콘 등록 | FR-32 |
| C2-04 | DesignTokens (기존 `core/theme.rs`, `ui/win/theme.rs` 확장) | core, ui | 간격 · 반지름 · 색 단계 · 상태 색 한 곳 정의 | FR-33 |
| C2-05 | IconButton (신규 `ui/win/icon_button.rs`) | ui | Segoe Fluent Icons 글리프 단추, 상태 · 툴팁 · 대체 글자 | FR-34 |
| C2-06 | SidebarModel (신규 `core/sidebar.rs`) | core | 따라가기 정책, 자동 펼침 기록, 너비 범위, 고정 목록 | FR-36 ~ 39 |
| C2-07 | Tree (기존 `ui/win/tree.rs`) | ui | 섹션 루트 · 고정 루트, 자동 펼침 접기 | FR-36, 38, 39 |
| C2-08 | SidebarSplitter (기존 `layout.rs`, `app.rs`) | ui | 사이드바 경계 끌기 · Ctrl+B | FR-37 |
| C2-09 | SettingsModel (기존 `core/settings.rs` 확장) | core | 새 항목 · 고정 목록 · 사이드바 상태 직렬화, 항목 목록 (범주 · 이름 · 설명) | FR-20, 42 |
| C2-10 | KeyCapture (신규 `core/keycapture.rs`) | core | 키 조합 해석 · 예약 키 · 충돌 판정 | FR-41 |
| C2-11 | SettingsWindow (기존 `ui/win/settings_dialog.rs` 재작성) | ui | 범주 · 카드 · 검색, 즉시 적용 | FR-40, 43 |
| C2-12 | PublishPublic (신규 `tools/publish-public.ps1`) | tools | 복사 · 검사 · 커밋 · 태그 | FR-44 |

## 2. 의존 (변경분)

```text
SettingsWindow --> SettingsModel, KeyCapture, IconButton, DesignTokens
Tree           --> SidebarModel, DesignTokens
SidebarSplitter --> SidebarModel
IconButton     --> DesignTokens
```

- core 는 여전히 Win32 를 모름 (C2-06, 09, 10 은 순수 로직, 시험 가능)
- 설정 저장은 1 사이클 원자적 저장 (임시 파일 후 교체) 그대로 사용

## 3. 결정

| 항목 | 결정 | 이유 |
|---|---|---|
| 사이드바 컨트롤 | `INameSpaceTreeControl` 유지, 루트를 섹션 단위로 추가 | 접근성 · 키보드 · 셸 메뉴를 그대로 사용 (Q7-A) |
| 설정 창 그리기 | Win32 자식 컨트롤 + 직접 그린 카드 배경 (D2D 아님) | 1 사이클 대화상자 구조 재사용, 고대비 자동 대응 |
| 아이콘 글꼴 | `Segoe Fluent Icons`, 없으면 `Segoe MDL2 Assets`, 둘 다 없으면 글자 | Q5-A |
| 아이콘 리소스 crate | `embed-resource` (rc.exe / llvm-rc 자동 탐색) | 승인 범위 1개, 매니페스트도 함께 이동 가능 |
