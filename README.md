# NotBadChat

Chat, voice and video straight between friends' computers. Mac and Windows. No server of ours, and everything is saved on your own computer.

## How it works

- **Setup** asks for a name and an email, then makes a private key on this computer. Nobody checks the email. Friends connect through an invite link, and you accept each request.
- **Chat** uses [iroh](https://iroh.computer): direct when possible, otherwise through a public relay that cannot read it.
- **Calls** use WebRTC and need a direct path. If there is none, the app says so.
- **Offline friends** get messages when both apps are open.
- **History** is encrypted on disk. The key is in the system keychain. Save a backup from Settings.

## What it protects, and what it doesn't

- **Your link:** anyone who has it can send you a request and see your name. Your email and photo stay hidden until you accept. Your link works until you choose **Make a new link**.
- **Names and emails are not checked.** People type their own. Accept only someone you sent your link to. If a friend changes theirs, the chat shows it.
- **Your internet address:** someone who has, or once had, your link can see when you are online, and may see your internet address. So can friends, the relay, and the public STUN servers that help start calls (Cloudflare and Google).
- **"From Claude"** is a label the sender's app adds. It is honest as long as their app is.
- **Your own computer:** a program running as you can do what you can do in NotBadChat.

Found a security problem? Please report it privately from the repository's **Security** tab, not in a public issue.

## Claude

`notbadchat` is a command that ships inside the app. Claude can message only the friends you switch on, always labelled as Claude. In the app, open Settings and choose **Copy setup text for Claude**. Run `notbadchat --help` for the rest.

## Layout

| Folder | What is in it |
| --- | --- |
| `crates/core` | Identity, friends, delivery, encryption, local history |
| `crates/cli` | The `notbadchat` command |
| `ui` | The screens. The UI rules are at the top of `ui/src/styles.css` |
| `src-tauri` | The desktop window, tray and notifications |
| `crates/devhost`, `e2e` | Test only: two real copies in two browsers |

The typeface is [Mona Sans](https://github.com/github/mona-sans), under the SIL Open Font License. It ships inside the app, so nothing is loaded from the web.

## Work on it

Needs Node 22, Rust, and the [Tauri requirements](https://v2.tauri.app/start/prerequisites/).

```
npm install
npm run dev        # run the app
npm run app        # build an installer for this computer
cargo build -p notbadchat-cli -p notbadchat-devhost && npm run ui && cargo test && npm run e2e
```

The **Installers** workflow on GitHub builds for Mac and Windows. They are not signed yet, so both systems warn on first open.

## License

The source is open to read, change and share for noncommercial use, under the [PolyForm Noncommercial License 1.0.0](LICENSE.md). Selling it, or using it in a business, needs permission from the owner. Pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md).
