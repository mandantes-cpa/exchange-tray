# Exchange Tray

**One exchange rate, always visible in the Windows 11 taskbar.**

Exchange Tray shows a single currency rate next to the clock, so you can glance at it while you work.
It is drawn to look like part of the taskbar:

![Exchange Tray's readout in the Windows 11 taskbar, left of the notification area and the clock](docs/readout.png)

Hover over it to see where the number comes from, when it was last updated, and whether it is still
current.

## What you can do with it

- **Watch any currency pair.** Pick the two currencies from the menu; the readout shows how much one
  unit of the first is worth in the second.
- **See which way the rate moved.** The small arrow points up or down compared with the previous
  reference day.
- **Choose where the number comes from.** Wise (live mid-market rate, no account needed), the
  European Central Bank (daily reference rates), or your own rate feed: a small Worker you deploy
  once, free. With the feed, the app only changes its number when the feed says the rate changed.
- **Show currency codes or symbols.** `PHP 64.09`, `USD/PHP 64.09`, or `$/₱ 64.09`.
- **Copy the details.** One menu item copies the rate, source and update time to the clipboard.
- **Keep your settings.** It remembers your pair and shows the last known rate at startup, so the
  widget is never blank while it fetches.
- **Let it fit in.** It follows your light or dark theme, scales with your display, and steps out of
  the way while a full-screen game or video is playing.

## What you need

- Windows 11 (64-bit). Windows 10 has not been tested.
- Nothing else: no administrator rights, no extra runtime, no services. It uses about 3 MB of memory.

## Install

> **A Windows warning on first run, with either option.** The app is not code-signed yet, so Windows
> calls the publisher unknown and may show *Windows protected your PC*. Click **More info → Run
> anyway**. This warning comes from the missing signature, not from anything the app does.

### Option 1: the installer (recommended)

1. Open the [Releases page](https://github.com/mandantes-cpa/exchange-tray/releases).
2. Download `ExchangeTray-<version>-x64.msi` — the newest release is at the top.
3. Double-click the downloaded file and follow the prompts. It installs for your account only, so
   Windows does not ask for an administrator password.
4. Start **Exchange Tray** from the Start menu. The readout appears next to the clock, just left of
   the notification area. **Start with Windows** is switched on for you, so it will be there the next
   time you sign in; you can turn that off from the menu.

To remove it later, see [Uninstall](#uninstall).

### Option 2: the portable app

There is no installation: it is a single `exchange-tray.exe`.

1. Download `exchange-tray.exe` from the
   [Releases page](https://github.com/mandantes-cpa/exchange-tray/releases).
2. Put it in a folder you plan to keep, for example `Documents\Exchange Tray`.
3. Double-click it. The readout appears next to the clock.
4. If you want it to start with Windows, right-click the tray icon and choose **Start with Windows**.
   Do this after the file is in its final folder, because Windows remembers that exact location.

## Use it

1. The rate sits in the taskbar, left of the notification area, next to any other small taskbar apps.
2. Click the readout, or click the tray icon, to open the menu.
3. Pick what you want from the menu:

| Menu item | What it does |
| --- | --- |
| **Refresh now (5 min ago)** | Fetches the latest rate immediately. The brackets show how old the number on screen is. |
| **Swap to PHP/USD** | Flips the two currencies around. |
| **From: USD** / **To: PHP** | Chooses the two currencies. The pair in use and the common ones are at the top of the list; **More currencies** holds the rest. |
| **Source: Wise / ECB / Feed** | Switches between Wise, the European Central Bank and your own rate feed. |
| **Rate feed address...** | Sets the address of your rate feed and switches to it. |
| **Show currency signs** | `$/₱ 64.09` instead of `USD/PHP 64.09`. |
| **Wise token...** | Adds or removes your optional Wise token (see below). |
| **Copy USD/PHP** | Copies the rate and its details to the clipboard. |
| **Start with Windows** | Starts the app automatically when you sign in. |
| **About** / **Exit** | Shows the version and sources, or closes the app. |

**Hover over the readout** to see the rate, which source it came from, the date and time of the quote, and any problem that needs your attention.

**The app also fetches without waiting for the timer**: when the PC wakes from sleep, when you unlock
the screen, and when you open the menu on a number that is more than two minutes old. While the screen
is locked it does not fetch at all, because nobody can read the number then.

**A dot after the number** (`PHP 64.09·`) means the rate is out of date — for example the source has
not published a new one, or the app has not been able to fetch for a while.

**On first start** the app picks the currencies for your Windows region. A machine set to the
Philippines starts with USD → PHP, for example. You can change it any time from the menu.

**With more than one monitor**, the readout docks to the taskbar of the display you started it from,
and stays there while it runs. Changing your displays makes it choose again.

## Optional: your own Wise token

The app works without any account. It uses Wise's public rate feed by default.

If you have a free Wise account, you can add a personal API token instead, which uses Wise's official
rate API:

1. Sign in at [wise.com/settings/api-tokens](https://wise.com/settings/api-tokens) (two-step
   verification must be on) and create a token. It is a long string starting with `eyJ`.
2. Open the menu and choose **Wise token...**.
3. Paste the token and click **Save**.

The token is kept in **Windows Credential Manager**, encrypted for your Windows account. It is never
written into a settings file or a log. To remove it, open **Wise token...** and save an empty box.

If Wise ever refuses the token (expired or revoked), the app quietly goes back to the public feed, the
menu shows **Wise token... (rejected)**, and hovering the readout tells you why.

## Where the numbers come from

- **Wise** — the live mid-market rate: the rate before any fees, so not necessarily what a transfer
  would get you. This project is not affiliated with Wise, and Wise's public feed may change or stop.
- **European Central Bank** — daily reference rates, published around 16:00 CET on working days. They
  are reference rates only; the ECB discourages using them for transactions.
- **Feed** — your own Worker, which reads the Wise mid-market rate and tells the app when it
  changed. While the rate holds still, the feed answers "not changed" and the app leaves the
  number alone. Setup: [exchange-tray-feed](https://github.com/mandantes-cpa/exchange-tray-feed).

## Change the settings by hand (optional)

Everything can be changed from the menu. If you prefer, the settings also live in a text file:

`%APPDATA%\ExchangeTray\config.toml`

To open that folder, paste the path into the address bar of File Explorer and press Enter. The file
contains comments explaining each line. The options are:

| Setting | Default | Meaning |
| --- | --- | --- |
| `from` | `USD` | The currency you are converting from. |
| `to` | `PHP` | The currency you are converting to. |
| `decimals` | `2` | How many decimal places to show (0–8). |
| `show_pair` | `true` | Show `USD/PHP` in front of the number. |
| `symbols` | `false` | Show currency signs instead of codes. |
| `show_trend` | `true` | Show the up/down arrow. |
| `refresh_minutes` | `1` | How often to fetch the live Wise rate. Wise stamps a new quote every minute, so `1` asks just after each one. The ECB publishes once a working day, so with that source the app asks about once a day, whatever this says. |
| `source` | `wise` | `wise` for the live rate, `ecb` for the daily reference rate, `feed` for your own rate feed. |
| `feed_url` | (empty) | Only for `source = "feed"`: the full address of your Worker, key included. The menu sets it with **Rate feed address...**. |

Changing something in the menu rewrites this file without its comments. If you edit the file by hand,
the app picks it up the next time it starts.

## Uninstall

**If you used the installer**

1. Open **Settings → Apps → Installed apps**, find **Exchange Tray** and choose **Uninstall**. Any
   running copy is closed for you.
2. Your settings and the cached rate are left behind on purpose, so a reinstall keeps your pair. To
   remove them too, delete the folders `%APPDATA%\ExchangeTray` and `%LOCALAPPDATA%\ExchangeTray`.
3. If you saved a Wise token, delete it: open **Credential Manager** in Control Panel, choose **Windows
   Credentials**, and remove `ExchangeTray/WiseToken`. You may also want to revoke the token on Wise's
   website.

**If you used the portable app**

1. Open the menu and choose **Exit**.
2. Turn off **Start with Windows** first, then delete `exchange-tray.exe` and the two folders above.
3. Remove the Wise token as described above.

Nothing else is installed either way — no services, no drivers, no scheduled tasks.

## If something looks wrong

- **The readout shows `—`.** There is no rate yet. The first fetch can take a few seconds; hover over
  the readout to see what is happening.
- **There is a dot after the number.** The rate is out of date, and hovering explains why.
- **The menu says the Wise token was rejected.** Your token has expired or been revoked. Save a new
  one, or leave it empty to use Wise's public feed.
- **The readout is hidden.** It hides itself while a full-screen game or video is playing, and comes
  back when you return to the desktop.
- **You need the details for a bug report.** The app keeps a small log at
  `%LOCALAPPDATA%\ExchangeTray\exchange-tray.log`.

## Privacy

Exchange Tray talks only to Wise (`wise.com`, `api.wise.com`) and the European Central Bank
(`www.ecb.europa.eu`). In feed mode it talks instead to the Worker address you pasted, and to
nothing else. There is no telemetry, no crash reporting, no update check and no account. Your Wise
token is stored encrypted by Windows and is only ever sent to Wise; the key in the feed address is
only ever sent to that Worker.

## Limitations

- One currency pair at a time. There is no history, no chart and no alerts.
- Windows 11 only, and it needs the taskbar to be visible.
- It docks to one taskbar; with several displays it chooses the one you started it on.

## License

MIT — see [LICENSE](LICENSE). You are free to use, change and share it, as long as the copyright
notice stays.

The exchange rates themselves are not covered by that licence: ECB rates come from the European
Central Bank and Wise rates from Wise, each under their own terms. Exchange Tray is not affiliated
with either.
