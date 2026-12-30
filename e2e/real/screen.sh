#!/bin/bash
# The real mouse and screen on a Mac, for popup.mjs: screen.sh click <x> <y> | shot <name>
case $1 in
  click)
    k=$(osascript -l JavaScript -e 'ObjC.import("AppKit"); $.NSScreen.mainScreen.backingScaleFactor')
    cliclick "c:$(($2 / k)),$(($3 / k))" ;;
  shot) source .github/shot.sh; shot "$2" ;;
esac
