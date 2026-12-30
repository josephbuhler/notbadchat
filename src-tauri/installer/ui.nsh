; The installer's window: one black window, one button, and the two bubbles of the logo.
; They start apart, move together as the files go in, and touch when NotBadChat is ready.
; Then your friend's bubble fills in, with one of the sign-in colors.
;
; Everything is drawn with ordinary Windows controls. Sizes are in pixels at 100% scale and go through ${Px}.
; The pictures come from art.mjs. Silent installs (/S) never get here.

!define ART "${__FILEDIR__}\art"
!system 'node "${TAURIDIR}/installer/art.mjs" "${ART}"' = 0

!define UI_BG 111111
!define UI_INK F4F4F4
!define UI_QUIET B4B4B4
!define UI_W 880
!define UI_H 520
!define UI_BUBBLE 216
!define UI_JOIN_X 628 ; where the two corners meet
!define UI_JOIN_Y 252
!define UI_GAP 24     ; how far each bubble starts from there
!define UI_COLORS 7

Var UiScale  ; in quarters: 4 is 100%, 6 is 150%
Var UiMe
Var UiFriend
Var UiHeadline
Var UiBody
Var UiButton
Var UiColor
Var UiPill
Var UiPillHover
Var UiHovering
Var UiAway   ; how far apart the bubbles are now, 1000 is the start and 0 is touching

!macro Px value out
  IntOp ${out} ${value} * $UiScale
  IntOp ${out} ${out} / 4
!macroend
!define Px "!insertmacro Px"

; With solid compression these must come first in the file, or the window opens late.
ReserveFile "${ART}\*.bmp"
ReserveFile "${TAURIDIR}\installer\fonts\*.ttf"

!macro UiArt scale
  ${Case} ${scale}
    File "/oname=$PLUGINSDIR\me.bmp" "${ART}\${scale}-me.bmp"
    File "/oname=$PLUGINSDIR\ring.bmp" "${ART}\${scale}-ring.bmp"
    File "/oname=$PLUGINSDIR\short.bmp" "${ART}\${scale}-short.bmp"
    File "/oname=$PLUGINSDIR\short-hover.bmp" "${ART}\${scale}-short-hover.bmp"
    File "/oname=$PLUGINSDIR\long.bmp" "${ART}\${scale}-long.bmp"
    File "/oname=$PLUGINSDIR\long-hover.bmp" "${ART}\${scale}-long-hover.bmp"
    ${Switch} $UiColor
      !insertmacro UiFriendArt ${scale} 0
      !insertmacro UiFriendArt ${scale} 1
      !insertmacro UiFriendArt ${scale} 2
      !insertmacro UiFriendArt ${scale} 3
      !insertmacro UiFriendArt ${scale} 4
      !insertmacro UiFriendArt ${scale} 5
      !insertmacro UiFriendArt ${scale} 6
    ${EndSwitch}
    ${Break}
!macroend
!macro UiFriendArt scale color
  ${Case} ${color}
    File "/oname=$PLUGINSDIR\friend.bmp" "${ART}\${scale}-friend${color}.bmp"
    ${Break}
!macroend

!macro UiFont face size quality out
  ${Px} ${size} $0
  IntOp $0 0 - $0
  System::Call 'gdi32::CreateFontW(i r0, i 0, i 0, i 0, i 400, i 0, i 0, i 0, i 0, i 0, i 0, i ${quality}, i 0, w "${face}") p .s'
  Pop ${out}
!macroend

!macro UiStatic style x y w h out
  ${Px} ${x} $0
  ${Px} ${y} $1
  ${Px} ${w} $2
  ${Px} ${h} $3
  System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i ${WS_CHILD}|${WS_VISIBLE}|${WS_CLIPSIBLINGS}|${style}, i r0, i r1, i r2, i r3, p $HWNDPARENT, p 0, p 0, p 0) p .s'
  Pop ${out}
!macroend

!macro UiPicture hwnd file
  System::Call 'user32::LoadImageW(p 0, w "$PLUGINSDIR\${file}.bmp", i 0, i 0, i 0, i 0x10) p .r0'
  SendMessage ${hwnd} ${STM_SETIMAGE} 0 $0 $0
!macroend

!define UiSay "!insertmacro UiSay"
!macro UiSay headline body
  SendMessage $UiHeadline ${WM_SETTEXT} 0 "STR:${headline}"
  SendMessage $UiBody ${WM_SETTEXT} 0 "STR:${body}"
!macroend

; Puts the bubbles $UiAway from each other.
Function UiPlace
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  ${Px} ${UI_GAP} $0
  IntOp $0 $0 * $UiAway
  IntOp $0 $0 / 1000
  ${Px} ${UI_JOIN_X} $1
  ${Px} ${UI_JOIN_Y} $2
  IntOp $3 $1 + $0
  IntOp $4 $2 + $0
  System::Call 'user32::SetWindowPos(p $UiFriend, p 0, i r3, i r4, i 0, i 0, i 0x15)'
  ${Px} ${UI_BUBBLE} $3
  IntOp $1 $1 - $3
  IntOp $2 $2 - $3
  IntOp $1 $1 - $0
  IntOp $2 $2 - $0
  System::Call 'user32::SetWindowPos(p $UiMe, p 0, i r1, i r2, i 0, i 0, i 0x15)'
  System::Call 'user32::UpdateWindow(p $HWNDPARENT)'
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; Moves the bubbles closer, slowing down at the end.
!define UiCloser "!insertmacro UiCloser"
!macro UiCloser away
  ${IfNot} ${Silent}
    Push ${away}
    Call UiGlide
  ${EndIf}
!macroend
Function UiGlide
  Exch $R0
  Push $R1
  ${Do}
    IntOp $R1 $UiAway - $R0
    ${If} $R1 <= 12
      StrCpy $UiAway $R0
      Call UiPlace
      ${Break}
    ${EndIf}
    IntOp $R1 $R1 / 5
    IntOp $R1 $R1 + 8
    IntOp $UiAway $UiAway - $R1
    Call UiPlace
    Sleep 12
  ${Loop}
  Pop $R1
  Pop $R0
FunctionEnd

; Lets the X in the title bar work. NSIS turns it off once files are going in.
!define UiAllowClose "!insertmacro UiAllowClose"
!macro UiAllowClose
  GetDlgItem $0 $HWNDPARENT 2
  EnableWindow $0 1
  System::Call 'user32::GetSystemMenu(p $HWNDPARENT, i 0) p .r0'
  System::Call 'user32::EnableMenuItem(p r0, i 0xF060, i 0)'
!macroend

; Loads a pill and writes the words on it.
!macro UiPaint file words out
  System::Call 'user32::LoadImageW(p 0, w "$PLUGINSDIR\${file}.bmp", i 0, i 0, i 0, i 0x2010) p .s'
  Pop ${out}
  System::Call 'gdi32::CreateCompatibleDC(p 0) p .r1'
  System::Call 'gdi32::SelectObject(p r1, p ${out}) p .r2'
  !insertmacro UiFont "NotBadChat Display" 17 5 $5
  System::Call 'gdi32::SelectObject(p r1, p $5)'
  System::Call 'gdi32::SetBkMode(p r1, i 1)'
  System::Call 'gdi32::SetTextColor(p r1, i 0x111111)'
  System::Call '*(i 0, i 0, i $R1, i $R2) p .r4'
  System::Call 'user32::DrawTextW(p r1, w "${words}", i -1, p r4, i 0x25)'
  System::Free $4
  System::Call 'gdi32::SelectObject(p r1, p r2)'
  System::Call 'gdi32::DeleteDC(p r1)'
  System::Call 'gdi32::DeleteObject(p $5)'
!macroend

; Shows the button. It is the installer's own Next button, so Enter, Space and screen readers work as usual.
!define UiShowButton "!insertmacro UiShowButton"
!macro UiShowButton file width words
  ${Px} ${width} $R1
  ${Px} 48 $R2
  ${Px} 6 $R3
  IntOp $R1 $R1 + $R3
  IntOp $R1 $R1 + $R3
  IntOp $R2 $R2 + $R3
  IntOp $R2 $R2 + $R3
  ShowWindow $UiButton ${SW_HIDE}
  !insertmacro UiPaint "${file}" "${words}" $UiPill
  !insertmacro UiPaint "${file}-hover" "${words}" $UiPillHover
  SendMessage $UiButton ${WM_SETTEXT} 0 "STR:${words}"
  SendMessage $UiButton ${BM_SETIMAGE} 0 $UiPill
  ${Px} 40 $0
  ${Px} 432 $1
  IntOp $0 $0 - $R3
  IntOp $1 $1 - $R3
  System::Call 'user32::SetWindowPos(p $UiButton, p 0, i r0, i r1, i R1, i R2, i 0x14)'
  ; Cuts off the button's own edge, which is the pill's black margin.
  IntOp $R1 $R1 - 5
  IntOp $R2 $R2 - 5
  System::Call 'gdi32::CreateRectRgn(i 5, i 5, i R1, i R2) p .r0'
  System::Call 'user32::SetWindowRgn(p $UiButton, p r0, i 1)'
  System::Call 'user32::InvalidateRect(p $HWNDPARENT, p 0, i 1)'
  EnableWindow $UiButton 1
  ShowWindow $UiButton ${SW_SHOW}
  ${NSD_SetFocus} $UiButton
  StrCpy $UiHovering 0
  ${NSD_CreateTimer} UiHover 40
!macroend

Function UiHover
  System::Call '*(i 0, i 0) p .r0'
  System::Call 'user32::GetCursorPos(p r0)'
  System::Call '*$0(l .r1)'
  System::Free $0
  System::Call 'user32::WindowFromPoint(l r1) p .r2'
  ${If} $2 = $UiButton
    StrCpy $3 1
  ${Else}
    StrCpy $3 0
  ${EndIf}
  ${If} $3 <> $UiHovering
    StrCpy $UiHovering $3
    ${If} $3 = 1
      SendMessage $UiButton ${BM_SETIMAGE} 0 $UiPillHover
    ${Else}
      SendMessage $UiButton ${BM_SETIMAGE} 0 $UiPill
    ${EndIf}
  ${EndIf}
FunctionEnd

; Sets up the window once, before the first page. The pages below only change its words and its button.
Function UiInit
  InitPluginsDir
  System::Call 'kernel32::GetTickCount() i .r0'
  IntOp $0 $0 >> 4
  IntOp $0 $0 & 0xFFFFFF
  IntOp $UiColor $0 % ${UI_COLORS}

  ; The largest scale that suits this screen and fits on it.
  System::Call 'user32::GetDpiForWindow(p $HWNDPARENT) i .r0'
  ${If} $0 = 0
  ${OrIf} $0 == "error"
    StrCpy $0 96
  ${EndIf}
  IntOp $UiScale $0 / 24
  System::Call '*(i, i, i, i) p .r9'
  System::Call 'user32::SystemParametersInfoW(i 0x30, i 0, p r9, i 0)'
  System::Call '*$9(i .r5, i .r6, i .r7, i .r8)'
  IntOp $7 $7 - $5
  IntOp $8 $8 - $6
  ${Do}
    ${If} $UiScale > 12
      StrCpy $UiScale 12
    ${ElseIf} $UiScale = 11
      StrCpy $UiScale 10
    ${ElseIf} $UiScale = 9
      StrCpy $UiScale 8
    ${ElseIf} $UiScale < 4
      StrCpy $UiScale 4
    ${EndIf}
    ${Px} ${UI_W} $1
    ${Px} 570 $2 ; with the title bar
    ${If} $UiScale = 4
    ${OrIf} $1 <= $7
    ${AndIf} $2 <= $8
      ${Break}
    ${EndIf}
    IntOp $UiScale $UiScale - 1
  ${Loop}

  ${Switch} $UiScale
    !insertmacro UiArt 4
    !insertmacro UiArt 5
    !insertmacro UiArt 6
    !insertmacro UiArt 7
    !insertmacro UiArt 8
    !insertmacro UiArt 10
    !insertmacro UiArt 12
  ${EndSwitch}
  File "/oname=$PLUGINSDIR\display.ttf" "${TAURIDIR}\installer\fonts\display.ttf"
  File "/oname=$PLUGINSDIR\text.ttf" "${TAURIDIR}\installer\fonts\text.ttf"
  ; 0x10 keeps the fonts private to the installer.
  System::Call 'gdi32::AddFontResourceExW(w "$PLUGINSDIR\display.ttf", i 0x10, p 0)'
  System::Call 'gdi32::AddFontResourceExW(w "$PLUGINSDIR\text.ttf", i 0x10, p 0)'

  ; Hide every control of the standard window, and shrink it, because each page shows some of them again.
  System::Call 'user32::GetWindow(p $HWNDPARENT, i 5) p .r0'
  ${DoWhile} $0 P<> 0
    ShowWindow $0 ${SW_HIDE}
    System::Call 'user32::SetWindowPos(p r0, p 0, i 0, i 0, i 0, i 0, i 0x14)'
    System::Call 'user32::GetWindow(p r0, i 2) p .r0'
  ${Loop}
  GetDlgItem $0 $HWNDPARENT 1018
  System::Call 'user32::SetWindowPos(p r0, p 0, i -9, i -9, i 1, i 1, i 0x14)'

  ; Window size and place: the middle of the screen.
  System::Call 'user32::SetDialogDpiChangeBehavior(p $HWNDPARENT, i 1, i 1)'
  System::Call 'user32::GetWindowRect(p $HWNDPARENT, p r9)'
  System::Call '*$9(i .r1, i .r2, i .r3, i .r4)'
  IntOp $3 $3 - $1
  IntOp $4 $4 - $2
  System::Call 'user32::GetClientRect(p $HWNDPARENT, p r9)'
  System::Call '*$9(i, i, i .r1, i .r2)'
  System::Free $9
  IntOp $3 $3 - $1
  IntOp $4 $4 - $2
  ${Px} ${UI_W} $1
  ${Px} ${UI_H} $2
  IntOp $3 $3 + $1
  IntOp $4 $4 + $2
  IntOp $1 $7 - $3
  IntOp $1 $1 / 2
  IntOp $1 $1 + $5
  IntOp $2 $8 - $4
  IntOp $2 $2 / 2
  IntOp $2 $2 + $6
  System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i r1, i r2, i r3, i r4, i 0x14)'
  SetCtlColors $HWNDPARENT ${UI_INK} ${UI_BG}

  ; A black title bar with only its buttons. Older Windows ignores what it does not know.
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 20, *i 1, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 35, *i 0x${UI_BG}, i 4)'
  System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 34, *i 0x333333, i 4)'
  System::Call 'uxtheme::SetWindowThemeAttribute(p $HWNDPARENT, i 1, *l 0x300000003, i 8)'

  !insertmacro UiStatic ${SS_BITMAP} 0 0 ${UI_BUBBLE} ${UI_BUBBLE} $UiMe
  !insertmacro UiStatic ${SS_BITMAP} 0 0 ${UI_BUBBLE} ${UI_BUBBLE} $UiFriend
  !insertmacro UiPicture $UiMe me
  !insertmacro UiPicture $UiFriend ring
  !insertmacro UiStatic ${SS_NOPREFIX} 36 256 586 106 $UiHeadline
  !insertmacro UiStatic ${SS_NOPREFIX} 40 364 580 56 $UiBody
  SetCtlColors $UiHeadline ${UI_INK} ${UI_BG}
  SetCtlColors $UiBody ${UI_QUIET} ${UI_BG}
  !insertmacro UiFont "NotBadChat Display" 80 4 $1
  SendMessage $UiHeadline ${WM_SETFONT} $1 0
  !insertmacro UiFont "NotBadChat Text" 17 5 $1
  SendMessage $UiBody ${WM_SETFONT} $1 0

  GetDlgItem $UiButton $HWNDPARENT 1
  System::Call 'uxtheme::SetWindowTheme(p $UiButton, w "", w "")'
  ${NSD_AddStyle} $UiButton 0x04008080 ; BS_BITMAP, BS_FLAT, and WS_CLIPSIBLINGS, without which it draws past the edge that UiShowButton cuts off
  ${NSD_AddStyle} $HWNDPARENT ${WS_CLIPCHILDREN}

  StrCpy $UiAway 1000
  Call UiPlace
FunctionEnd

Function UiWelcome
  ${If} $PassiveMode = 1
    Abort
  ${EndIf}
  nsDialogs::Create 1018
  Pop $0
  ${If} $ExistingVersion == ""
    ${UiSay} "${PRODUCTNAME}" "Video calls, voice and chat with your friends.$\r$\nNo server. It all stays on your computer."
    ${UiShowButton} short 168 "Install"
  ${Else}
    nsis_tauri_utils::SemverCompare "${VERSION}" $ExistingVersion
    Pop $VersionCompareResult
    ${If} $VersionCompareResult = 1
      ${UiSay} "${PRODUCTNAME}" "Version $ExistingVersion becomes ${VERSION}. Your friends and messages stay.$\r$\nIf ${PRODUCTNAME} is open, this closes it."
      ${UiShowButton} short 168 "Update"
    ${ElseIf} $VersionCompareResult = 0
      ${UiSay} "${PRODUCTNAME}" "You already have version ${VERSION}. Your friends and messages stay.$\r$\nIf ${PRODUCTNAME} is open, this closes it."
      ${UiShowButton} short 168 "Reinstall"
    ${Else}
      ${UiSay} "${PRODUCTNAME}" "You have version $ExistingVersion, which is newer than this one.$\r$\nGoing back to ${VERSION} may not work with your messages."
      ${UiShowButton} short 168 "Go back"
    ${EndIf}
  ${EndIf}
  nsDialogs::Show
FunctionEnd

Function UiPageLeave
  ${NSD_KillTimer} UiHover
  ShowWindow $UiButton ${SW_HIDE}
  System::Call 'user32::InvalidateRect(p $HWNDPARENT, p 0, i 1)'
FunctionEnd

Function UiInstalling
  FindWindow $0 "#32770" "" $HWNDPARENT
  System::Call 'user32::SetWindowPos(p r0, p 0, i -9, i -9, i 1, i 1, i 0x14)'
  ShowWindow $UiButton ${SW_HIDE}
  ${If} $PassiveMode = 1
    ${UiSay} "Updating." "${PRODUCTNAME} opens again when it's done."
  ${Else}
    ${UiSay} "Hang on." "Putting ${PRODUCTNAME} on your computer."
  ${EndIf}
FunctionEnd

; Called at the end of the install.
Function UiConnected
  ${IfNot} ${Silent}
    ${UiCloser} 0
    !insertmacro UiPicture $UiFriend friend
    System::Call 'user32::UpdateWindow(p $HWNDPARENT)'
    Sleep 350
  ${EndIf}
FunctionEnd

Function UiFinished
  ${If} $PassiveMode = 1
    Abort
  ${EndIf}
  nsDialogs::Create 1018
  Pop $0
  ; Closing the window here is fine too: it is installed.
  ${UiAllowClose}
  SetErrorLevel 0
  ${UiSay} "Not bad." "${PRODUCTNAME} is ready."
  ${UiShowButton} long 248 "Open ${PRODUCTNAME}"
  nsDialogs::Show
FunctionEnd

Function UiOpen
  Call UiPageLeave
  Call RunMainBinary
FunctionEnd

; Stops the install and says why. NSIS has no page or callback for that, so nothing here may use Abort by itself.
!define UiFail "!insertmacro UiFail"
!macro UiFail reason
  Push "${reason}"
  Call UiFailed
  Abort "${reason}"
!macroend
Function UiFailed
  Exch $1
  ${If} ${Silent}
    !insertmacro WriteErrorToConsole "$1$\n"
  ${Else}
    ${UiSay} "Okay, bad." "$1$\r$\nThen open this installer again."
    ${UiAllowClose}
  ${EndIf}
  Pop $1
FunctionEnd

; Unpacks one file. Something can hold the old one for a moment, so it tries for 10 seconds.
!macro UiFile name instruction
  !define UiFileId ${__LINE__}
  SetOverwrite try
  StrCpy $R8 0
  again_${UiFileId}:
    ClearErrors
    ${instruction}
    IfErrors 0 done_${UiFileId}
    IntOp $R8 $R8 + 1
    IntCmp $R8 20 0 wait_${UiFileId}
    ${UiFail} "Another program is using ${name}. Restart your computer."
  wait_${UiFileId}:
    Sleep 500
    Goto again_${UiFileId}
  done_${UiFileId}:
  SetOverwrite on
  !undef UiFileId
!macroend

; Closes NotBadChat if it is open. The same as Tauri's CheckIfAppIsRunning, without its question: the first page said so.
Function UiCloseApp
  !insertmacro RestartManager_StartSession $R7
  ${If} $R7 == ""
    Return
  ${EndIf}
  !insertmacro RestartManager_RegisterFile $R7 "$INSTDIR\${MAINBINARYNAME}.exe"
  ${If} $0 = 0
    System::Call 'RSTRTMGR::RmGetList(p R7, *i .r1, *i .r2, p 0, *i .r3) i .r0'
    ${If} $0 = 234 ; something has it open
      System::Call 'RSTRTMGR::RmShutdown(p R7, i ${RmForceShutdown}, p 0) i .r0'
      ${If} $0 <> 0
        !insertmacro RestartManager_EndSession $R7
        ${UiFail} "${PRODUCTNAME} didn't close. Quit it from its icon near the clock."
      ${EndIf}
    ${EndIf}
  ${EndIf}
  !insertmacro RestartManager_EndSession $R7
FunctionEnd
