# Changelog: Lumara for LG webOS

All notable changes to Lumara for LG webOS are documented here. Entries are generated at release time by
[git-cliff](https://git-cliff.org) from Conventional Commit messages, combined with the curated
highlights from `UNRELEASED.md`. Versions follow [Semantic Versioning](https://semver.org) and
are tagged `webos-v<version>`.

## 1.1.1 (2026-12-31)

### Fixes

- **Subtitles:** "Find subtitles" in the player also searches through Bazarr when the server has it linked, and says why when Bazarr can't help with a title. It used to ask only Jellyfin's own subtitle plugins. Needs version 1.5.1 of the Companion plugin.

## 1.1.0 (2026-12-31)

### Features

- **Plugin settings:** Every plugin with settings opens them inside Lumara, from Server > Plugins, instead of sending you to Jellyfin's dashboard. On a TV they're laid out for the remote. Plugins whose settings can't work that way say so.
- **Companion settings:** The Lumara Companion plugin has its own settings screen in Lumara: the web app, the look of the sign-in screen with a live preview, linked services, requests, household rows and maintenance notices.
- **Now playing:** With Jellystat linked, Server > Now playing shows what each person has watched lately and how often the title has been played, plus viewing history for the last 7, 30 or 90 days: plays by day, how they played, and the most watched films and shows.

### Improvements

- **Now playing:** Each stream is a card with its picture, progress and device, and people who are only connected are listed below, once per device.

### Fixes

- **Phone layout:** Pages no longer slide a few pixels sideways.
- **Server on a TV:** The menu's panel ends with the menu, instead of leaving an empty box beside long pages.

## 1.0.3 (2026-12-31)

### Features

- **Profiles:** Your name at the top right now opens a menu for changing who's watching. Anyone who has signed in on that device is one press away, without a password and without signing you out.

### Improvements

- **Screen saver:** On TVs it also comes on when a film has been paused for the time you chose. Any button brings the paused film back.
- **Accounts:** Signing out asks first and says that it takes signing in again to come back. Then Lumara goes straight to "Who's watching?" if the device knows only one server.

### Fixes

- **Screen saver:** The button that ends it no longer brings it back, black, a few seconds later. Typing on the TV's keyboard keeps it away too, and before anyone has signed in it shows the Lumara logo.
- **Quick Connect:** Scanning a TV's code with a phone that's signed in as someone else no longer signs the TV in as them unnoticed. The phone asks who it's for, and the TV checks that it's the person you picked.
- **Plugins:** Removing a plugin asks with Remove selected, so pressing OK twice removes it, and the selection then moves to Restart. It used to start on Cancel.

## 1.0.2 (2026-12-30)

### Features

- **Slow connections:** When your connection can't keep up with a video, Lumara says how fast it is and offers a Lower quality button, instead of a loading circle that never ends. The original stays the default.
- **Player:** 4K, HDR10, Dolby Vision, Dolby Atmos and DTS:X badges sit beside the title and say what you're really getting, so a Dolby Vision film your TV shows in HDR10 says HDR10. Settings can turn them off.
- **Player:** When a film or episode starts, its age rating (PG-13, TV-MA and so on) slides into the corner for a few seconds. Settings can turn it off.
- **Player:** A new setting, Left and right buttons, lets the arrows go along the player's buttons instead of jumping through the film. It's under Settings > Playback, and jumping stays the default.

### Improvements

- **Pressing Play:** The title goes straight to the top corner, where the player shows it, instead of stopping in the middle first.
- **Requests:** An approved request says "Requested", with a film's cinema and digital release dates or a show's next episode under it. The dates need Companion plugin 1.4.0 on your server.
- **Opening a title:** An upright poster turns over like a card, with the title's wide picture on its back, which grows into the page before the words come in. Cards that are already wide, like Continue watching, go straight there.

### Fixes

- **Remote:** Play now only plays and Pause only pauses, so pressing Play twice no longer stops the film. Stop, Rewind and Fast forward work too, on remotes that have them.
- **Playback:** When the server or the network drops out during a film, Lumara says so and carries on from the same place once it's back. It used to say the file might be damaged.
- **Resume:** A film or episode you've already watched and are watching again now offers Resume, where it only offered Play before.
- **Playback:** Leaving a film the server is converting takes half a second at most, down from almost two.
- **Subtitles:** They step aside while you look for a spot on the timeline, so the time no longer covers them.
- **Home:** The clock and your name stay readable over bright artwork, and letters like g and y in the banner's title are no longer cut off.
- **Player:** The age rating at the start slides all the way back behind its line. Short ones like PG stopped halfway and vanished.
- **Details:** Scores from IMDb, Rotten Tomatoes and others are back in their place under About. They had moved to the corner of the page.
- **Quick Connect:** Scanning the code on a TV opens Lumara's own approval page where Lumara is the server's web app, with the code filled in and the name it will sign in as. It used to open the standard Jellyfin app, and people had to switch back. It needs the current Companion plugin on your server.
- **Player:** Playback info lists the picture's size once. A second line appears only when the size on screen differs from the file's.
- **Player:** The title's logo no longer shows twice for a moment on its way to the corner when a film starts on a busy device.
- **Patch notes:** Opening an update from the notifications starts on its version number. On a TV the whole page fits the screen, so the bottom of the notes is no longer cut off.
- **Plugins:** Updating a plugin asks with Install selected, so pressing OK twice updates it. The button fills up while the server installs it and says when it's done, then the selection moves to Restart. It used to start on Cancel and gray out.
- **Player:** With the controls hidden, OK, the wheel of a Magic Remote and the space bar always pause and play. OK used to press the button used last, which could open the subtitles instead. That button is still remembered when an arrow brings the controls back.
- **Plugins:** The Server screen no longer stops responding after an update. Jellyfin can list the new version twice until it restarts, and each plugin now shows once.

## 1.0.1 (2026-12-29)

### Improvements

- **Random:** Pick again slides the next title in once its poster is ready, and never suggests the same title twice in a row. The dialog and its buttons no longer jump around while it picks.
- **Opening a title:** The poster you choose comes toward you and melts into its page, where the picture and the words follow.
- **Pressing Play:** The page's picture dims like a cinema and the title moves to the middle while the film opens, instead of the screen going black first.

### Fixes

- **Updates:** "Check for updates" in Settings, About now finds new versions of the LG app. In 1.0.0 it always said there was no public release yet.
- **Screen saver:** Changing from one title to the next is now a smooth fade. The picture used to flash and the name disappeared at once. It also no longer stays black when the server misses its first request for titles.

## 1.0.0 (2026-12-29)

### Features

- **First release:** Lumara for LG TVs with webOS 5 or newer (2020 and later models) and a Jellyfin server, version 10.11 or 12.
- **Playback:** Films and episodes play from the original file whenever the TV can, in 4K, HDR and Dolby Vision. If only the sound is a problem, the server converts the sound and leaves the picture alone.
- **Playback info:** While something plays, you can see whether picture or sound is being converted, why, and at what bitrate.
- **Resume:** Lumara saves your place when you leave for another app or input or switch the TV off, and keeps it in step with your other Jellyfin apps.
- **Sound and subtitles:** Change the language in the middle of a film without reloading it when the TV allows. Subtitles can have their own size, color, font and position, dim for HDR films, show two languages at once, or be shifted when they're out of step.
- **Episodes:** Skip intros and credits where your server marks them, go straight to the next episode, and get asked whether you're still watching.
- **Home:** A banner with artwork from your library and rows you can choose and reorder, including recommendations worked out on the TV itself.
- **Browsing:** Libraries with sorting and filters, collections, playlists, people and studios, search across everything, and a button that picks something for you.
- **Music and live TV:** Play your music with a mini player while you browse, and watch channels and recordings from Jellyfin.
- **Profiles:** Choose who's watching when Lumara opens, keep several servers and people on one TV, hide profiles you don't need, and lock kids' profiles with a PIN.
- **Remote:** Made for the arrow keys, and the Magic Remote's pointer works everywhere too. The four color buttons do what you choose in Settings > This TV.
- **Appearance:** Dark, OLED black and Light themes, 15 accent colors, and settings for text size, motion, posters and the navigation bar.
- **With the Lumara Companion plugin:** Request films and shows through Seerr, see the release calendar and downloads, write reviews, save bookmarks, hide spoilers, and take your settings along to other devices.
- **Privacy:** Lumara talks to your own server and nobody else. Checking for new versions is off until you turn it on in Settings > About.
