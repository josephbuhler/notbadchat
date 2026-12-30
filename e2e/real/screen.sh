#!/bin/bash
# The real mouse and screen on a Mac, for popup.mjs and settings.mjs: screen.sh front | click <x> <y> | press <x> <y>, in points | click-in <x> <y>, in the window | key <arrow-down or return> | shot <name>
case $1 in
  click)
    k=$(osascript -l JavaScript -e 'ObjC.import("AppKit"); $.NSScreen.mainScreen.backingScaleFactor')
    cliclick "c:$(($2 / k)),$(($3 / k))" ;;
  front) osascript -e 'tell application "System Events" to set frontmost of (first process whose name is "notbadchat-app") to true' ;;
  press) cliclick "c:$2,$3" ;;
  click-in)
    p=$(osascript -e 'tell application "System Events" to get position of window 1 of (first process whose name is "notbadchat-app")')
    cliclick "c:$((${p%%,*} + $2)),$((${p##*, } + $3))" ;;
  key) cliclick "kp:$2" ;;
  shot) source .github/shot.sh; shot "$2" ;;
esac
