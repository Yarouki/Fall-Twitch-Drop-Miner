<p align="center"><img src="docs/images/logo.svg" width="112" alt="The Fall leaf"></p>

<h1 align="center">Fall, a Twitch drops miner for Windows</h1>

<p align="center">Earns Twitch drops and channel points while you do something else.</p>

<p align="center"><a href="https://github.com/Yarouki/Fall-Twitch-Drop-Miner/releases/latest"><b>Download Fall.exe for Windows</b></a></p>

<p align="center"><img src="docs/images/games.webp" width="900" alt="Fall moves from game to game, and its colour follows the cover"></p>

Twitch hands out rewards in games for hours spent watching streams. Fall is a Twitch drops miner: it
does the watching for you. It picks a channel, counts the minutes and claims each reward the moment it
is ready. No video is opened, so it can run beside your game or while you are AFK. Closing the window
sends it to the tray.

It works with every game that gives drops for watching. Rust, Escape from Tarkov, VALORANT and Rocket
League are examples, and the search in the app covers all games on Twitch.

## Mining Twitch drops

Fall watches the busiest channel that counts for the reward and moves on when it goes offline or stops
counting.
You decide which games come first by dragging them into order. For everything else it takes the
reward with the least time to spare, so as few as possible run out.

Press any reward on the line to see how long it still takes:

<p align="center"><img src="docs/images/reward.webp" width="820" alt="The details of a reward, with a large picture and the time left"></p>

Under Drops you find every running campaign, what you have claimed so far and how long Fall watched.
Points shows the balance on each channel.

<p align="center">
  <img src="docs/images/drops.webp" width="49%" alt="Every running campaign with its progress">
  <img src="docs/images/collection.webp" width="49%" alt="The collection of claimed rewards">
  <img src="docs/images/statistics.webp" width="49%" alt="Time watched and drops claimed per day">
  <img src="docs/images/points.webp" width="49%" alt="Channel points on every channel">
</p>

All channels and rewards in these pictures are made up.

If you want to see what is going on, the stream plays inside the window with its chat. That takes a
press of a button and never starts by itself.

## Collecting channel points

You decide when points matter more than drops. A switch on the first page puts them first: Fall then
watches the channels on your list, in your order, and earns drops only while none of them is live. Or
press play beside any channel you follow, and Fall stays there until the stream ends. A star on a
channel makes Fall leave a drop whenever that channel goes live.

<p align="center"><img src="docs/images/channels.webp" width="820" alt="Channel points first: the channel Fall watches, the list it follows and the games that wait"></p>

It tells you when a drop would run out of time meanwhile. With nothing to earn at all, Fall collects
points by itself.

Fall claims bonus chests and can bet on predictions with a strategy you choose. Betting is off until
you turn it on.

## Before you use it

Twitch's [terms of service](https://legal.twitch.com/en/legal/terms-of-service/) forbid using the
site through automated programs, and Fall is one. Twitch can suspend an account for that. Whether
you take the risk is up to you.

Fall is not made by, or connected to, Twitch or any of the games shown here.

## Getting started

1. Download `Fall.exe` from the [latest release](https://github.com/Yarouki/Fall-Twitch-Drop-Miner/releases/latest)
   and put it wherever you like. There is no installer.
2. Start it. Windows warns about the file because it is not signed: press **More info**, then
   **Run anyway**. If you would rather not, you can build Fall yourself.
3. Sign in. You type your password on Twitch's own page. Fall doesn't read it, it only keeps the
   sign-in Twitch hands back.
4. Link your game accounts to Twitch. Without the link a reward cannot reach you, and Fall marks the
   campaigns where it is missing.

Fall is made for Windows 11. It works with one Twitch account. The help page in the app explains the
rest.

## Checking the download

GitHub builds every release from the source in this repository. With the
[GitHub CLI](https://cli.github.com) you can verify that the file you have is the one it built:

```powershell
gh attestation verify Fall.exe --repo Yarouki/Fall-Twitch-Drop-Miner
```

The SHA-256 of the file is on the release page. Compare it with `Get-FileHash Fall.exe`.

## Building it yourself

You need [Rust](https://rustup.rs) 1.92 or newer with the Visual Studio C++ build tools, and
[Node.js](https://nodejs.org) 22.18 or newer.

```powershell
git clone https://github.com/Yarouki/Fall-Twitch-Drop-Miner
cd Fall-Twitch-Drop-Miner/ui
npm ci
npm run tauri -- build
```

The result is `target\release\fall.exe`. To work on the app with live reload, run
`npm run tauri -- dev` instead of the last line.

## Your data

Everything stays on your computer. Settings, history and logs are in `%APPDATA%\Fall`, and the window
keeps its own files in `%LOCALAPPDATA%\app.fall.miner`. To start over, turn off
starting with Windows, close Fall and delete both folders. The Twitch sign-in is encrypted for your Windows account.

Fall talks to Twitch. Once a day it also asks GitHub whether there is a newer version, and you can
turn that off in the settings.

## License

[MIT](LICENSE). The licenses of the work of others in Fall are in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
