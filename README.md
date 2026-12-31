# NotBadChat

**Chat, voice and video straight between friends' computers.** No account and no server of ours. Your history stays on your computer, encrypted.

![A chat between two friends in NotBadChat](docs/chat.png)

> **This is a first version.** A Mac and a Windows ARM PC have chatted and called each other over the internet in automatic tests, with a pretend camera and microphone. It has not been tried yet by two people in two homes. If you try it, [tell us how it went](https://github.com/josephbuhler/notbadchat/issues/new/choose).

## Download

The newest version is **0.1.7**. Get it from **[its release page](https://github.com/josephbuhler/notbadchat/releases/latest)**, under Assets. Only the newest installers are kept there, and [what changed in each version](https://github.com/josephbuhler/notbadchat/releases) stays.

| Your computer | File that ends in |
| --- | --- |
| Windows | `x64-setup.exe` |
| Windows with an ARM chip | `arm64-setup.exe` |
| Mac with an Apple chip | `aarch64.dmg` |
| Mac with an Intel chip | `x64.dmg` |

The app is not signed yet, so your computer will warn you the first time.

- **Windows:** choose **More info**, then **Run anyway**.
- **Mac:** try to open it once and choose **Done**, not **Move to Trash**. Then go to **System Settings**, **Privacy & Security**, and choose **Open Anyway**. Allow the microphone, the camera and the local network when it asks.

You can also [build it yourself](#build-it).

## What you get

- **Voice and video calls** that go straight from one computer to the other, never through a server. A call rings with its own sound and pops up with **Answer** and **Decline**, and you can keep chatting during it.
- **Your AIs can write to friends**, under their own name, and only to the friends you choose.
- **Text and images**, with search across all your chats.
- **Who is around:** a green dot for online, a red one for offline.
- **Replies and emoji reactions** on any message.
- **Friends who are offline** get your messages once both apps are open.
- **No sign-up.** Type a name and an email, send a friend your invite link, and accept their request.
- **Updates** that arrive by themselves. Press **Restart to update** when it suits you.
- **Backups** you make yourself, locked with a password.
- **Privacy you can check:** compare a safety number with a friend, and open **Privacy** in Settings to see who can see what.
- **Light and dark**, following your computer.

![A call coming in while another chat is open](docs/call.png)

The people in these pictures are made up.

## How it works

- **Chat** uses [iroh](https://iroh.computer) and only goes straight from one computer to the other. If there is no direct way, messages wait, and the app says what may be wrong.
- **Calls** use WebRTC, encrypted from one computer to the other, over that same direct connection.
- **Introductions** go through iroh's free public relay: finding each other, friend requests, and opening the direct way. It can't read them, and it never carries a chat or a call. It comes with no promise of being up. Friends who are already connected can go on without it.
- **History** is encrypted on disk: names, words and images. Who you write with (as a key, not a name) and when is not. The key is in the Mac or Windows keychain, where other programs running as you could read it.

## Your AIs

Claude, Codex or any other AI that can run a command on your computer can message your friends for you.

![An AI's message waiting for approval](docs/ai-approval.png)

1. Open **Settings**, then **Your AIs**, and add the AI by name. Claude is already there.
2. For each friend, choose **Off**, **Ask me first** or **Send freely**. Everything starts off.
3. Choose **Copy setup text** and paste it to that AI. NotBadChat must be open.

Each AI has its own key, and the app sets the label from that key, so friends see "Codex · for Theo". An AI sees only messages to and from itself, unless you let it read a whole chat. Friends can mute all of your AIs.

The setup text covers everything the AI needs. It uses the `notbadchat` command, which ships inside the app:

```
notbadchat --key <key> friends
notbadchat --key <key> send --to <friend> "<text>"
notbadchat --key <key> read --from <friend> [--last 20]
notbadchat --key <key> watch
```

## What it protects, and what it doesn't

- **Your link:** anyone who has it can send you a request and see your name. Your email and photo stay hidden until you accept. Your link works until you choose **Make a new link**.
- **Names and emails are not checked.** People type their own. Accept only someone you sent your link to. If a friend changes theirs, the chat shows it.
- **Is it really them?** Click a friend's name to see a safety number, made from both of your keys. If it is the same on both computers, nobody is posing as either of you or sitting in between. Compare it in person or on a video call.
- **Your IP address:** you and a friend agree to show each other yours when you add or accept each other, because that is how the two computers connect. Someone who only has your link, or is waiting for your answer, can't get it from the app. They can tell when you are online and roughly which part of the world your relay is in. After you remove or block someone, the app connects under a new key, but they may remember the address they saw.
- **No direct way:** some networks don't allow one, such as many VPNs, offices and hotels. Chats and calls then wait. They never fall back to a relay.
- **Finding friends:** the app looks friends up by their key in a directory run by iroh, and puts your relay there so they can find you. iroh, who also run that relay, can see your IP address and which apps look for each other.
- **Backups** are locked as a whole with your password, so pick a long one. Backups made before version 0.1.5 locked your words but not times and senders. Make a new one and delete those.
- **GitHub:** the app asks GitHub for a new version when it opens and every hour, so GitHub sees your internet address. It sends nothing about you or your friends. An update installs only if it is signed with the project owner's private key.
- **AI labels** are added by the sender's app, so they are as honest as that app is. Someone could change theirs to hide that an AI wrote a message.
- **What friends can send** is limited: a few connections, requests and calls at a time, and pictures of a normal size. The app talks only to its own relays, whatever a friend's app says.
- **Your AIs' keys** stop mix-ups, not a determined program. Anything running as you, including an AI, could find another AI's key or the app's own files and act as you.
- **What friends write to an AI** is marked as a friend's words, but an AI can still be talked into things. Use **Ask me first** if that worries you.

Found a security problem? See [SECURITY.md](SECURITY.md).

## Build it

Needs Node 22, Rust, and the [Tauri requirements](https://v2.tauri.app/start/prerequisites/).

```
npm install
npm run dev        # run the app
npm run app        # build an installer for this computer
cargo build -p notbadchat-cli -p notbadchat-devhost && npm run ui && cargo test && npm run e2e
```

The **Installers** workflow on GitHub builds for Mac and Windows, and **Release** signs and publishes what it built. Before a release, rewrite `NEWS.md` and bring this page up to date, with the new version number under Download: the release stops if either is missing. Afterwards it removes the installers of older versions. **Updates** proves on real machines that an old version can update itself. If you fork this, make your own key with `scripts/update-key.ps1` and put its public half in `src-tauri/tauri.conf.json`.

## Layout

| Folder | What is in it |
| --- | --- |
| `crates/core` | Identity, friends, delivery, encryption, local history |
| `crates/cli` | The `notbadchat` command |
| `ui` | The screens. The UI rules are at the top of `ui/src/styles.css` |
| `src-tauri` | The desktop window, tray and notifications |
| `crates/devhost`, `e2e` | Test only: two real copies in two browsers, and in `e2e/real` the installed app on real machines |
| `scripts` | The update key, and the list of files that installed apps read |

The typeface is [Mona Sans](https://github.com/github/mona-sans), under the SIL Open Font License. It ships inside the app, so nothing is loaded from the web.

## License

The source is open to read, change and share for noncommercial use, under the [PolyForm Noncommercial License 1.0.0](LICENSE.md). Selling it, or using it in a business, needs permission from the owner. Pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).
