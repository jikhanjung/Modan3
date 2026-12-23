Modan3 GUI 시제품 (egui, Tauri)
===============================

Modan3의 화면을 egui와 Tauri 중 무엇으로 만들지 정하기 위한 시험판입니다. 같은 화면을 두 가지로
만들었습니다. 저장 기능은 없고, 실제 작업에 쓰는 프로그램이 아닙니다.

실행
----

코드 서명을 하지 않아서 처음 실행할 때 경고가 나옵니다.

- Windows: modan3-egui.exe, modan3-tauri.exe. 경고 창에서 "추가 정보" -> "실행".
  Tauri 쪽은 WebView2가 필요합니다 (Windows 11에는 들어 있습니다).
- macOS (12 이상): 압축을 푼 폴더에서 터미널로
      xattr -dr com.apple.quarantine .
  를 한 번 실행한 뒤 앱을 엽니다.
- Linux (Ubuntu 24.04 이상): 필요한 패키지는
      sudo apt install libwebkit2gtk-4.1-0 libxkbcommon-x11-0

3D 메시는 기본으로 구(egui)와 정육면체(Tauri)를 보여 줍니다. 다른 OBJ 파일은 명령줄에서 넘깁니다.
Windows에서는 OBJ 파일을 exe 위에 끌어다 놓아도 됩니다. 파일을 열지 못하면 3D 메시 탭에 이유가
빨간 글씨로 나옵니다.

    modan3-egui.exe mesh.obj
    "Modan3 egui prototype.app/Contents/MacOS/modan3-egui" mesh.obj

확인할 것
---------

1. 표: 칸에 한글을 입력합니다. 글자를 조합하는 중에 다른 칸을 클릭하거나 창 크기를 바꿔 봅니다.
   글자가 사라지거나 두 번 들어가지 않는지 봅니다.
2. 3D 메시: 큰 OBJ를 열고 돌립니다. 네 뷰가 모두 부드러운지, 클릭한 곳의 표면에 점이 찍히는지
   봅니다.
3. 2D 윤곽: 점을 끌 때 마우스를 늦지 않게 따라오는지 봅니다.
4. 고해상도 화면에서 글자와 선이 또렷한지 봅니다.
