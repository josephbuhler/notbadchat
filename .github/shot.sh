# Puts a small screenshot of the Mac's screen in the job log, as base64 between two marks.
shot() {
  screencapture -x "/tmp/$1.png" || return 0
  sips -Z 1000 -s format jpeg -s formatOptions 45 "/tmp/$1.png" --out "/tmp/$1.jpg" > /dev/null
  echo "SHOT-BEGIN $1"
  base64 -i "/tmp/$1.jpg" | fold -w 200
  echo "SHOT-END"
}
