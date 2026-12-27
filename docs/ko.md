# NoteRivet · 지난 결정과 출처 찾기

[English](../README.md) · [도구 입력 예시와 개인정보 안내(영어)](tools.md) · [Apache-2.0](../LICENSE) · [고지](../NOTICE)

NoteRivet은 여러 AI가 같은 컴퓨터에 결정을 저장하고, 나중에 관련된 기록 한 건을 출처와 함께 찾도록 돕습니다. 근거를 찾지 못하면 결과를 비워 둡니다.

실행 파일과 명령 이름은 그대로 `mem`입니다.

기존 실험에서 사실을 묻는 문제는 **120개 응답 중 32개에서 119개로** 정답이 늘었습니다. 규칙 적용과 계산은 **31개에서 30개로** 나아지지 않았습니다. 가상 프로젝트에 대한 작은 모델 세 개의 응답을 합산한 수치입니다. 아래 AI나 기본 단어 검색의 성적은 아닙니다.

대화를 자동으로 수집하거나 모델을 학습시키지 않습니다. 출처의 진위도 판단하지 않습니다. 저장 파일은 **암호화되지 않습니다.**

## Linux에서 30초 설치

이미 빌드한 실행 파일이 있을 때의 설치입니다. 소스만 있다면 먼저 [빌드](#소스에서-빌드)를 마치세요. 저장소 맨 위에서 다음 명령을 실행합니다. 폴더가 이미 있다면 덮어쓰지 말고 새 폴더를 정하세요.

```sh
mkdir -m 700 "$HOME/.decision-mem" && install -m 700 target/release/mem "$HOME/.decision-mem/mem" && cd "$HOME/.decision-mem"
```

방금 들어간 폴더에서 **쓸 프로그램의 한 줄만** 실행하세요. 순서대로 Claude Code, Codex CLI, Gemini CLI, Antigravity CLI입니다. 프로그램의 사용자 설정에 `mem`이 추가됩니다. 이미 쓰는 등록명이면 다른 이름을 고르세요.

```sh
claude mcp add -s user -t stdio mem -e MEM_PICKER=off MEM_EMBED=off "MEM_DB=$PWD/mem.db" -- "$PWD/mem"
codex mcp add mem --env MEM_PICKER=off --env MEM_EMBED=off --env "MEM_DB=$PWD/mem.db" -- "$PWD/mem"
gemini mcp add -s user mem "$PWD/mem" -e MEM_PICKER=off -e MEM_EMBED=off -e "MEM_DB=$PWD/mem.db"
agy mcp add -e MEM_PICKER=off -e MEM_EMBED=off -e "MEM_DB=$PWD/mem.db" mem -- "$PWD/mem"
```

다른 프로그램에서도 같은 폴더에서 등록하면 `mem.db`를 공유합니다. 위 명령은 보조 검색 프로그램 두 가지를 모두 끄지만, 연결한 AI가 검색 결과를 자기 모델에 보낼 수 있습니다. 비밀번호나 비밀 정보는 저장하지 마세요.

## 서로 다른 대화에서 써 보기

1. **저장** — `remember`로 “견본 책자의 표지는 청록색”을 저장해 줘. subject는 `책자`, kind는 `decision`, verdict는 `accepted`, 출처는 who `연습팀`, when `2026-01-15`, where `시안노트:3`이야. 저장 번호도 알려 줘.
2. **새 대화에서 검색** — `find`로 subject `책자`, query `표지`, need `색상`을 찾아줘. 출처를 보여 주고, 기록이 없으면 없다고 말해 줘.
3. **수정·삭제** — 같은 주제로 새 기록을 저장할 때 `supersedes`에 이전 번호를 넣으면 기존 기록은 검색에서 빠집니다. `forget`은 지정한 번호만 영구 삭제합니다. 새 기록을 지워도 예전 기록이 되살아나지 않습니다.

## 소스에서 빌드

최신 안정판 Rust와 Cargo, C 컴파일러, 링커가 필요합니다. SQLite는 같이 빌드합니다. 저장소 맨 위에서 실행하세요. 처음 컴파일하는 시간은 설치 시간과 별개입니다.

```sh
RUSTFLAGS="--remap-path-prefix=$HOME=." CFLAGS="-ffile-prefix-map=$HOME=." cargo build --release --locked -j 6
cargo test --locked -j 6
```

실행 파일은 `target/release/mem`입니다. 첫 줄은 사용자 홈 경로를 다른 표시로 바꿉니다. 모든 환경의 모든 경로를 숨기지는 못하므로 재배포 전에는 실행 파일을 따로 확인하세요.

## 숫자를 읽을 때

이전 버전에서 가상 프로젝트 20개를 바탕으로 만든 한국어 사지선다 100문제를 작은 모델 세 개에 각각 물었습니다. 사실과 최신 결정 40문제, 규칙 적용과 계산 40문제, 질문에 이미 답이 있는 20문제입니다. 마지막 유형은 검색 전후 모두 60개 응답 중 43개가 맞았습니다. 세 모델은 서로 답을 주고받지 않았습니다.

프로젝트당 후보 네 개를 두고 단어와 BGE-M3 의미 검색을 함께 사용했습니다. 모델을 통한 후보 선택은 껐습니다. 기록이 필요 없는 20문제 중 16개에도 관련 없는 기록을 내놓았습니다. 별도로 잰 검색 시간을 더하면 평균은 44.8ms에서 132.8ms로 늘었습니다. 실행 준비와 전송 시간은 뺐습니다.

같은 자료에서 만든 문제와 답을 이용한 실험이며 자료 자체는 포함하지 않았습니다. 이후 검색만 다시 확인했을 때 모델의 답을 새로 채점하지 않았습니다. 실제 업무의 성과나 전반적인 추론 능력 향상을 보여 주는 수치가 아닙니다.
