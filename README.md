# Exchange Tray

**One exchange rate, always visible in the Windows 11 taskbar.**

Exchange Tray shows a single currency rate next to the clock, so you can glance at it while you work.
It is drawn to look like part of the taskbar:

![Exchange Tray's readout in the Windows 11 taskbar, left of the notification area and the clock](docs/readout.png)

Hover over it to see where the number comes from, when it was last updated, and whether it is still
current.

## How it works

Cloudflare watches the rate. Exchange Tray waits.

1. A small Cloudflare Worker, [exchange-tray-feed](https://github.com/mandantes-cpa/exchange-tray-feed),
   checks the Wise mid-market rate once a minute.
2. When the rate changes, the Worker writes the new number down and sends it to every app that is
   waiting.
3. Exchange Tray holds one quiet connection open. It changes its number only when that message
   arrives. It never asks Wise itself, and it has no timer behind the readout. The feed also says
   after each check, so a stopped monitor marks the number stale instead of leaving a live dot.

The app therefore uses no CPU while the rate holds still, and the traffic while idle is the
keep-alive of one connection, a few bytes a minute.

## What you can do with it

- **Watch any currency pair.** Pick the two currencies from the menu; the readout shows how much one
  unit of the first is worth in the second.
- **See which way the rate moved.** The small arrow points up or down compared with the rate before.
- **Show currency codes or symbols.** `PHP 64.09`, `USD/PHP 64.09`, or `$/₱ 64.09`.
- **Copy the details.** One menu item copies the rate, its time and the state of the connection to
  the clipboard.
- **Keep your settings.** It remembers your pair and shows the last rate it was given at startup, so
  the widget is never blank while it connects.
- **Let it fit in.** It follows your light or dark theme, scales with your display, and steps out of
  the way while a full-screen game or video is playing.

## What you need

- Windows 11 (64-bit). Windows 10 has not been tested.
- Your own rate feed: a free Cloudflare Worker. Setup takes about five minutes and is described in
  the [feed's README](https://github.com/mandantes-cpa/exchange-tray-feed).
- No administrator rights, no extra runtime and no services.

## Install

> **A Windows warning on first run, with either option.** The app is not code-signed yet, so Windows
> calls the publisher unknown and may show *Windows protected your PC*. Click **More info → Run
> anyway**. This warning comes from the missing signature, not from anything the app does.

There is no installer: the app is one file, `exchange-tray.exe`.

1. Open the [Releases page](https://github.com/mandantes-cpa/exchange-tray/releases).
2. Download `exchange-tray.exe` — the newest release is at the top.
3. Put it in a folder you plan to keep and double-click it. The readout appears next to the clock,
   just left of the notification area.
4. Right-click the tray icon and turn on **Start with Windows**, so it starts when you sign in.
5. To be sure the file arrived whole, compare its SHA-256 with the one in `SHA256SUMS.txt` on the
   same release page: `Get-FileHash exchange-tray.exe -Algorithm SHA256` in PowerShell.

Windows keeps the file locked while the app runs, so choose **Exit** from the menu before you
replace it with a newer download.

## Set it up

1. Deploy the feed once, following its README. It ends with an address like
   `https://exchange-tray-feed.your-name.workers.dev/v1/YOUR_KEY/rate`.
2. Right-click the tray icon, or click the readout, and choose **Settings...**.
3. Paste the address in **Rate feed address**, press **Test** to check it, then **Save**. The
   readout fills in as soon as the feed answers.

The same address also lives in `%APPDATA%\ExchangeTray\config.toml` as `feed_url`, if you prefer to
paste it there.

## Use it

| Menu item | What it does |
| --- | --- |
| **Refresh now** | Connects again, which makes the feed answer with the current rate at once. |
| **Swap to PHP/USD** | Flips the two currencies around. |
| **From: USD** / **To: PHP** | Chooses the two currencies. The pair in use and the common ones are at the top of the scrolling list. |
| **Feed: live · changed 5 min ago** | A grey line that says where the connection stands and how long ago the rate last changed. |
| **Settings...** | Opens the settings window: the pair, the label, the decimals, the arrow, the rate feed address and Start with Windows. |
| **Feed status in browser** | Opens the feed's status page: the watched pairs and the time of the last check. |
| **Copy USD/PHP** | Copies the rate and its details to the clipboard. |
| **Start with Windows** | Starts the app automatically when you sign in. |
| **About** / **Exit** | Shows what the app does, the version and the file locations, with buttons to copy the text or open the config and log folders; **Exit** closes the app. |
| **Check for updates** | Asks GitHub for the newest release and says the answer in a small window. |
| **Download update (vX.Y.Z)** | Appears only when a newer release exists; opens its page, where the new exe is downloaded. |

**Settings** opens one window with every setting:

- **The preview** shows the readout as the taskbar will draw it, so each change is visible before
  you save.
- **From** and **To** pick the currencies. Type a code, a currency or a country to find one.
- **Label** picks `PHP` (Code), `USD/PHP` (Pair) or `$/₱` (Signs).
- **Decimals** (`-` / `+`, 0 to 8) picks how many places the number shows.
- **Show up/down arrow** turns the trend arrow on or off.
- **Rate feed address** holds the address of your feed; **Test** tries it and says whether the key
  was accepted.
- **Start with Windows** starts the app when you sign in.

**Save** keeps the changes; **Cancel** leaves the settings as they were.

**Hover over the readout** to see the rate, when Wise made the quote, whether the connection is live,
and any problem that needs your attention. When the feed's last check of Wise failed, the same line
says why (for example `Wise answered HTTP 429`), and the reason goes when a check works again. On a
weekend, an old quote also says **Market closed**.
This is a simple guess: exact market hours and public holidays are not checked.

**A dot after the number** (`PHP 64.09·`) means the number can no longer be trusted: the connection
to the feed has been down for more than ten minutes. A rate that holds still for a whole weekend is
not marked, because a connected feed has nothing to say while the number does not change; the
tooltip still shows when Wise made the quote.

**A newer release** is looked for once at each start, with one request to GitHub's public releases
page. It needs no account, key or setting, and it is quiet: only the menu shows the answer. Choose
**Check for updates** to ask again; the answer arrives in a small window.

**The connection is remade** when the PC wakes from sleep, when you unlock the screen, when the pair
changes, and when you choose **Refresh now**. A dropped connection is retried at once, then after 1,
2, 4, 8, 16 and 32 seconds, and from then on every minute.

**When the network drops**, the readout stays as it is. Nothing pops up, nothing restarts and the
number does not move. The tooltip says the app is not connected and gives the reason; that reason
is the one from the first failure, and it goes when the link is back. A drop shorter than ten
minutes leaves the readout unchanged. After ten minutes without a message from the feed, the dot
joins the number, and the next message takes it away.

**When the PC wakes or you unlock it**, the app remakes the connection at once and restarts its
waiting timers, so the number does not flicker grey in the moment before the new link answers. A
number that was current before the sleep is still current after it, until the feed says otherwise.

**On first start** the app picks the currencies for your Windows region, opens the settings window
with that pair filled in, and puts the cursor in the feed address box. A machine set to the
Philippines starts with USD → PHP, for example. You can change the pair at any time from the menu
or the settings window.

## Where the numbers come from

- **Wise** — the live mid-market rate: the rate before any fees, so not necessarily what a transfer
  would get you. Your own Worker reads it once a minute, so Exchange Tray never contacts Wise.
- **Cloudflare** — the Worker and its storage. Free of charge at this size. See the
  [feed's README](https://github.com/mandantes-cpa/exchange-tray-feed).

Exchange Tray is not affiliated with Wise. Wise's public feed may change or stop.

## Change the settings by hand (optional)

Everything can be changed in the settings window. If you prefer, the settings also live in a text
file:

`%APPDATA%\ExchangeTray\config.toml`

| Setting | Default | Meaning |
| --- | --- | --- |
| `from` | `USD` | The currency you are converting from. |
| `to` | `PHP` | The currency you are converting to. |
| `decimals` | `4` | How many decimal places to show (0–8). |
| `show_pair` | `true` | Show `USD/PHP` in front of the number. |
| `symbols` | `false` | Show currency signs instead of codes. |
| `show_trend` | `true` | Show the up/down arrow. |
| `feed_url` | (empty) | The full address of your rate feed, key included. |

Changing something in the menu rewrites this file without its comments. If you edit the file by
hand, the app picks it up the next time it starts.

## Uninstall

1. Open the menu and choose **Exit**.
2. Turn off **Start with Windows** first, then delete `exchange-tray.exe`.
3. Your settings and the cached rate are left behind on purpose, so the next copy keeps your pair.
   To remove them too, delete `%APPDATA%ExchangeTray` and `%LOCALAPPDATA%ExchangeTray`.
4. Delete the Worker and its key if you no longer want the feed.

Nothing else was installed — no services, no drivers, no scheduled tasks.

## If something looks wrong

- **The readout shows `—`.** There is no rate yet. The menu line says whether the app is connecting,
  and the log says why it could not.
- **The menu says `Feed: no feed address set`.** Paste the address with **Rate feed address...**.
- **It says the feed refused the key.** The key in the address is not the one the Worker holds. Copy
  the address again from the feed's README.
- **There is a dot after the number.** The connection to the feed has been down for a while.
  Hover over the readout for the reason.
- **The rate stopped moving.** Hover over the readout. If the feed's last check of Wise failed, the
  tooltip gives the reason, for example `Wise answered HTTP 429`. The feed waits and tries again
  after a short pause.
- **The readout is hidden.** It hides itself while a full-screen game or video is playing, and comes
  back when you return to the desktop.
- **You need the details for a bug report.** The app keeps a small log at
  `%LOCALAPPDATA%\ExchangeTray\exchange-tray.log`.

## Privacy

Exchange Tray talks to one address: your own rate feed. There is no telemetry, no crash reporting,
no update check and no account. The key in the feed address is only ever sent to that Worker. The
last rate is kept on your own disk, so the readout is filled straight away on the next start.

## Limitations

- One currency pair at a time. There is no history, no chart and no alerts.
- Windows 11 only, and it needs the taskbar to be visible.
- It docks to one taskbar; with several displays it chooses the one you started it on.
- It needs your own Worker. There is no shared public feed.

## License

MIT — see [LICENSE](LICENSE). You are free to use, change and share it, as long as the copyright
notice stays.

The exchange rates themselves are not covered by that licence: Wise rates come from Wise, under its
own terms.
