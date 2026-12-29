# Installing Lumara on an LG TV

You need an LG smart TV with **webOS 5.0 or newer** (2020 and later models) and a Jellyfin server
the TV can reach. To see the TV's version, open **Settings → Support → TV Information** (the names
differ a little between years).

Lumara isn't in the LG Content Store yet, so it's installed from a computer, or from Homebrew
Channel if your TV has it. Pick one:

| | Use it when | Updates |
|---|---|---|
| [Developer Mode](#developer-mode) | your TV is a normal LG TV | from the computer; the session has to be renewed |
| [Homebrew Channel](#homebrew-channel) | your TV already has Homebrew Channel (most often a rooted TV) | on the TV itself |

Lumara itself never needs a rooted TV.

## Developer Mode

Developer Mode is LG's own way to run apps from outside its store. It's free. Two things to know
first:

- **It runs out.** A session lasts about 1000 hours, which is six weeks. When it ends, the TV removes
  the apps installed this way, Lumara included. Renewing takes a few seconds, but only while the
  session is still running. See [Keeping it installed](#keeping-it-installed).
- **One TV per account.** Signing in on a second TV with the same LG developer account turns
  Developer Mode off on the first.

### 1. Prepare the TV

1. Create an LG developer account at [webostv.developer.lge.com](https://webostv.developer.lge.com).
   It's separate from the LG account the TV uses for its store.
2. On the TV, open the LG Content Store (called **Apps** on newer TVs), search for **Developer
   Mode** and install it.
3. Open the Developer Mode app and sign in with the developer account.
4. Turn on **Dev Mode Status**. The TV restarts.
5. Open the app again and turn on **Key Server**. Leave the app open: it shows the TV's IP address
   and a six-character passphrase, which you need in a moment. Capitals matter.

### 2. Install Lumara from a computer

The computer has to be on the same network as the TV.

1. Install [webOS Dev Manager](https://github.com/webosbrew/dev-manager-desktop/releases) (Windows,
   macOS or Linux), a free tool made by the webOS homebrew community.
2. Add your TV to it with the IP address and passphrase from the Developer Mode app.
3. Download `Lumara-webOS-<version>.ipk` from the
   [newest release](https://github.com/gdavidson26/Lumara-WebOS/releases/latest).
4. In webOS Dev Manager, open the TV's apps, choose to install a file, and pick the one you
   downloaded.

Lumara is now among the TV's apps. You can turn **Key Server** off again. **Dev Mode Status** has to
stay on.

<details>
<summary>With LG's command line instead</summary>

```bash
npm install -g @webos-tools/cli
ares-setup-device                      # add the TV: port 9922, user "prisoner"
ares-novacom --device <tv> --getkey    # asks for the passphrase
ares-install --device <tv> Lumara-webOS-<version>.ipk
```

</details>

### Keeping it installed

Open the Developer Mode app about once a month and choose **Extend** next to the remaining time. The
TV needs to be online for that. If the session has already run out, turn Developer Mode on again and
reinstall Lumara; you'll have to sign in to your server again.

## Homebrew Channel

If your TV has [Homebrew Channel](https://www.webosbrew.org/), it can install Lumara and offer you new
versions.

1. Open Homebrew Channel, go to its settings and choose **Add repository**.
2. Enter this address:

   ```text
   https://raw.githubusercontent.com/gdavidson26/Lumara-WebOS/main/apps.json
   ```

3. Lumara is now in the list. Open it and choose **Install**.

## First start

1. Enter your server's address, such as `http://192.168.1.20:8096`. TVs don't let apps search the
   network, so Lumara can't find the server by itself.
2. Sign in with your password, or use **Quick Connect**: open Lumara's code on your phone or type it
   in any Jellyfin app you're signed in to.

Lumara opens on a page where you choose who's watching. If you live alone, turn off **Ask who's
watching at start** in **Settings → Home**.

## Updating

- **Homebrew Channel:** open it, choose Lumara, then **Update**.
- **Developer Mode:** install the new file over the old one, the same way as before. You stay signed
  in and keep your settings.

Lumara can tell you when a new version is out: turn on **Settings → About → Check for updates
automatically**. It's off until you do. The check is one request to GitHub and says nothing about you
or your server.

## Removing Lumara

Remove it like any other app, from the TV's app list. That also removes the sign-in and settings kept
on the TV. Nothing changes on your server.

## When something doesn't work

| Problem | Try this |
|---|---|
| webOS Dev Manager can't find the TV | Check that both are on the same network, that **Key Server** is on, and that the IP address is still the one in the Developer Mode app. A fixed address for the TV in your router's settings saves trouble later. |
| It finds the TV but can't add it | Type the passphrase again with its capitals. If that doesn't help, clear the check marks under the TV's **User Agreements**, let it restart, accept them again, and turn **Key Server** back on. |
| Lumara has disappeared | The Developer Mode session ran out. See [Keeping it installed](#keeping-it-installed). |
| Lumara can't reach the server | Open the same address in the TV's web browser. An `https` address with a certificate you made yourself is refused by the TV; use the server's local `http` address instead. |
| A film doesn't play, or has no sound | Note the film's video and audio format, your TV's model and Lumara's version (**Settings → About** shows both), and [open an issue](https://github.com/gdavidson26/Lumara-WebOS/issues). |

## Checking a download

Every release has a `SHA256SUMS.txt`. On Windows PowerShell:

```powershell
Get-FileHash .\Lumara-webOS-<version>.ipk -Algorithm SHA256
```

On macOS and Linux: `sha256sum -c SHA256SUMS.txt --ignore-missing`. The values must match. Homebrew
Channel checks this for you.
