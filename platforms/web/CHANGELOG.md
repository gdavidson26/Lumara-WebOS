# Changelog: Lumara Web

All notable changes to Lumara Web are documented here. Entries are generated at release time by
[git-cliff](https://git-cliff.org) from Conventional Commit messages, combined with the curated
highlights from `UNRELEASED.md`. Versions follow [Semantic Versioning](https://semver.org) and
are tagged `web-v<version>`.

## 1.3.1 (2026-12-31)

### Fixes

- **Subtitles:** "Find subtitles" in the player also searches through Bazarr when the server has it linked, and says why when Bazarr can't help with a title. It used to ask only Jellyfin's own subtitle plugins. Needs version 1.5.1 of the Companion plugin.

## 1.3.0 (2026-12-31)

### Features

- **Plugins' own pages:** Where a plugin brings its own settings page, that page opens inside Lumara, in Lumara's colors. It needs version 1.5.0 of the Companion plugin on your server.
- **Plugin settings:** Every plugin with settings opens them inside Lumara, from Server > Plugins, instead of sending you to Jellyfin's dashboard. On a TV they're laid out for the remote. Plugins whose settings can't work that way say so.
- **Companion settings:** The Lumara Companion plugin has its own settings screen in Lumara: the web app, the look of the sign-in screen with a live preview, linked services, requests, household rows and maintenance notices.
- **Now playing:** With Jellystat linked, Server > Now playing shows what each person has watched lately and how often the title has been played, plus viewing history for the last 7, 30 or 90 days: plays by day, how they played, and the most watched films and shows.

### Improvements

- **Now playing:** Each stream is a card with its picture, progress and device, and people who are only connected are listed below, once per device.

### Fixes

- **Phone layout:** Pages no longer slide a few pixels sideways.
- **Server on a TV:** The menu's panel ends with the menu, instead of leaving an empty box beside long pages.

## 1.2.1 (2026-12-31)

### Features

- **Profiles:** Your name at the top right now opens a menu for changing who's watching. Anyone who has signed in on that device is one press away, without a password and without signing you out.

### Improvements

- **Screen saver:** On TVs it also comes on when a film has been paused for the time you chose. Any button brings the paused film back.
- **Accounts:** Signing out asks first and says that it takes signing in again to come back. Then Lumara goes straight to "Who's watching?" if the device knows only one server.

### Fixes

- **Screen saver:** The button that ends it no longer brings it back, black, a few seconds later. Typing on the TV's keyboard keeps it away too, and before anyone has signed in it shows the Lumara logo.
- **Quick Connect:** Scanning a TV's code with a phone that's signed in as someone else no longer signs the TV in as them unnoticed. The phone asks who it's for, and the TV checks that it's the person you picked.
- **Plugins:** Removing a plugin asks with Remove selected, so pressing OK twice removes it, and the selection then moves to Restart. It used to start on Cancel.

## 1.2.0 (2026-12-30)

### Features

- **Slow connections:** When your connection can't keep up with a video, Lumara says how fast it is and offers a Lower quality button, instead of a loading circle that never ends. The original stays the default.
- **Player:** 4K, HDR10, HDR10+, Dolby Vision, Dolby Atmos and DTS:X badges sit beside the title and say what you're really getting, so a Dolby Vision film your screen shows in HDR10 says HDR10. Settings can turn them off.
- **Player:** When a film or episode starts, its age rating (PG-13, TV-MA and so on) slides into the corner for a few seconds. Settings can turn it off.
- **Player:** A new setting, Left and right buttons, lets the arrows go along the player's buttons instead of jumping through the film. It's under Settings > Playback, and jumping stays the default.

### Improvements

- **Random:** Pick again slides the next title in once its poster is ready, and never suggests the same title twice in a row. The dialog and its buttons no longer jump around while it picks.
- **Pressing Play:** The page's picture dims like a cinema and the title moves to the top corner, where the player shows it, instead of the screen going black first.
- **Requests:** An approved request says "Requested", with a film's cinema and digital release dates or a show's next episode under it. The dates need Companion plugin 1.4.0 on your server.
- **Opening a title:** An upright poster turns over like a card, with the title's wide picture on its back, which grows into the page before the words come in. Cards that are already wide, like Continue watching, go straight there.

### Fixes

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

## 1.1.0 (2026-12-29)

### Features

- **Languages:** Choose the audio and subtitle languages you prefer, and when subtitles show: always, only for films in another language, only forced ones, or never.
- **Two languages:** Show a second set of subtitles above the first or at the top of the picture. Pick a language in Settings > Subtitles, or choose a track while watching.
- **Subtitle timing:** When subtitles come too early or too late, move them a quarter of a second at a time from the player's Subtitles menu.
- **Find subtitles:** If your account may manage subtitles, the player can search for ones the film doesn't have. Your server downloads them.
- **HDR subtitles:** Give subtitles over HDR pictures their own color and background, or dim them.
- **Playback info:** For the picture and the sound it says whether you get the original or what the server converts it to, each with its bitrate. It can also show dropped frames and connection speed, and stay in the corner while you watch.
- **Skipping:** Choose what happens to intros, recaps and credits separately: a button, skip by itself, or nothing. Skipping back can use a different step than skipping forward.
- **Sleep timer:** The player can pause after 15 to 90 minutes, or stop at the end of the film or episode.
- **Still watching?:** After five episodes in a row without a button press, Lumara asks before it plays another. Change the number or turn it off in Settings > Playback.
- **Up next:** Choose when the next episode is offered: at the credits, or 15 to 90 seconds before the end.
- **Navigation:** The top bar shows icons that open up with their name, and a Library entry lists all your libraries. Choose which places it shows, and their order, in Settings > Navigation.
- **Random:** A button in the top bar suggests a film or show you haven't watched, and plays it if you like it.
- **Updates:** Notifications tell you when Lumara was updated or a newer version is out, and open its patch notes inside Lumara.
- **Accent color:** Pick from 15 colors, eight of them new, including pink, rose, red, teal and lime.
- **Profiles:** Hide people from "Who's watching?" on one device, and show them again whenever you like.
- **Clock:** Choose a 12-hour or 24-hour clock, or follow your device.

### Improvements

- **Sign in:** Signing in has its own full screen. Lumara remembers your servers and shows everyone's picture, and only then asks for a password if the account needs one.
- **Home banner:** Titles fade smoothly from one to the next, and the banner waits for the next picture instead of jumping to it.
- **Home and title pages:** The artwork fills the top of the screen, behind the navigation bar. Title pages start with what helps you choose; genres, scores and file details are in an About section further down.
- **Shows:** The main button on a show's page and on the Home banner plays the episode you're up to, and the page opens on its season.
- **Search:** Before you type anything, Search lists your genres to browse.
- **Sound:** When a film has the same language in a format your device plays, Lumara picks that one instead of having the server convert the other. You can turn this off in Settings > Playback.
- **Audio and subtitles:** Tracks are listed by language, with the format and notes such as "Hearing impaired" underneath, instead of the file's own long names.
- **Seeking:** Quick presses and a held key are added up into one jump. Before, every press reloaded a converted film.
- **Player:** The controls show when the title will end, and its artwork stands in while it opens. Episodes late in a long series start sooner.
- **Posters:** The quality tag (4K, 1080p and so on) and the watched mark use your accent color, so they're easy to spot.
- **Title pages:** They no longer list the streaming services that have a title: you already have it.

### Fixes

- **Audio tracks:** Choosing another track, such as another language or a commentary, now plays that track. Before, the film could reload with the same sound.
- **Going back:** Back returns to the poster you opened, with the library, search or season you were in, instead of the top of the page.
- **Playback:** Leaving a film before it starts also stops the server from repackaging it in the background.
- **Loading:** Pages open right away after a title with many cast photos.
- **Home banner:** Devices without live blur no longer show a second, shifted copy of the banner's picture behind it.
- **Light theme:** White title logos are readable, and the player's menus can be read.
- **Phones:** Libraries no longer slide sideways, sliders have a line of their own, and dialogs open over the whole screen.
- **Requests:** Declining, withdrawing or removing a request asks first, so one press too many can't turn one down.
- **Cast and crew:** Someone with several jobs on a film is listed once, with all of them.
- **Title logos:** A title whose logo is missing on the server shows its name instead of a broken picture.

## 1.0.1 (2026-12-27)

### Fixes

- **Playback:** Leaving a film whose sound or picture was being converted no longer puts your saved place back to where you started watching.

## 1.0.0 (2026-12-25)

### Features

- **Served by your server:** when the Lumara Companion plugin hosts Lumara Web, it connects to that server by itself and goes straight to sign-in. A "Use the standard Jellyfin app" button switches back whenever you like.
- **Playback:** Movies and episodes play right in the browser. Files your browser can open play untouched; otherwise the server only repackages or converts what's needed, and Playback info tells you which and why.
- **Player:** Resume where you left off, skip back and forward, switch audio and subtitle tracks, see thumbnails while seeking, skip intros and credits, and roll into the next episode with a countdown you can cancel.
- **Subtitles:** Text subtitles are drawn by Lumara at the size and background you choose, and image (PGS) subtitles are drawn on the device too, so the picture never has to be converted for them. ASS and SSA subtitles keep their own fonts, colours, positions, fades and movement, including fonts that come inside the video file.
- **Keyboard:** Space or K plays and pauses, J and L jump, F goes full screen, M mutes, C and V step through subtitle and audio tracks, I shows playback info, O skips an intro, N plays the next episode, Z fits or fills the picture, and + and - change the speed. / opens search, H goes home and ? lists every shortcut. Every key can be changed in Settings > Keyboard shortcuts.
- **Phones, tablets and computers:** Lumara Web now lays itself out for the device: swipeable rows, bigger tap targets and a bottom sheet for tracks on touch screens, and readable text in any size of browser window.
- **Look and feel:** New Lumara Glass design with a warm focus glow, three themes (Dark, OLED black, Light) and automatic glass quality that adapts to older TVs.
- **Remote navigation:** Arrow keys move focus the way you'd expect on a TV, and Lumara remembers your place in each row.
- **Settings:** Customize the theme, accent color, glass opacity, text size, motion and the order of rows on the home screen. Changes apply instantly and are saved on the device.
- **Sign in:** Connect to a Jellyfin server by its address and sign in with a password or Quick Connect, so on a TV you can approve a short code from your phone instead of typing a password with the remote.
- **Home:** Your real Continue watching, Next up, recently added and library rows, with a large banner for what you're watching.
- **Browse and search:** Open any library, a title's details with cast, seasons and episodes, and search across everything as you type.
- **Accounts:** Keep several servers or users on one device and switch between them.
- **Playback settings:** Choose streaming quality, the most audio channels to receive, how far skips jump, what happens at intros and credits, autoplay of the next episode, and subtitle size and background. "Never convert video" plays files as they are or stops and explains why.
- **Styled subtitles:** ASS and SSA subtitles, common in anime, are drawn with their own fonts, colors, positions, fades and movement, and signs appear where they belong instead of at the bottom. Fonts that come inside the video are used too. Turn off Styled subtitles in Settings to show them as plain text in your own size and background.
- **Picture size:** A new button in the player (or Z) switches between showing the whole picture and filling the screen without black bars, and Lumara remembers your choice.
- **Watched:** Mark any film, episode or show as watched or unwatched from its page.
- **Formats at a glance:** A title's page shows its resolution, HDR or Dolby Vision, video codec and main audio format.
- **Accounts:** Add another person on the server you're using without typing its address again.
- **Rows with a mouse:** Arrows appear at the ends of a row when you point at it, to scroll it without a keyboard.
- **Spotlight:** The banner on Home takes turns showing your five newest films and shows with a soft crossfade. A pill under it fills up until the next title, and the dots let you jump to any of them. Choose 2 to 10 titles and how long each stays in Settings > Home screen; pointing at the banner pauses it.
- **Poster tags:** Posters can show their quality (4K, 1080p, 720p or SD), HDR or Dolby Vision, and rating in the corner. Quality is on by default; turn each on or off in Settings > Home screen.
- **Pause screen:** After a few seconds paused, the controls give way to the title, a short summary, when it would end if you carry on, and how it's playing. Any key or mouse move brings the controls back.
- **Details:** A title's page shows its release date, studio, critics' score and file size, with links to IMDb, TMDB, Letterboxd or TVDB on computers and phones.
- **Bookmarks:** Press B or the bookmark button while watching to save the moment. Bookmarks show as marks on the scrub bar and on the title's page, where choosing one plays from there. Needs the Lumara Companion plugin on your server.
- **Hide titles:** Hide a film or show from Home and your libraries without losing your progress, and bring it back from Settings > Home screen. Needs the Lumara Companion plugin.
- **Spoiler Guard:** Turn it on for a show and its episodes you haven't watched keep blurred pictures and hidden summaries, everywhere in Lumara and on every device. Needs the Lumara Companion plugin.
- **Reviews:** Rate a title out of 10 and add a few words; everyone on your server can read them on the title's page. Needs the Lumara Companion plugin.
- **Server page for admins:** See who's watching, whether each stream plays directly or is being converted and why, read the server's activity log, and send a short message to one screen or all of them.
- **Maintenance notices:** When an admin schedules maintenance, a banner counts down to it and shows the admin's message. If only admins may use the server during it, everyone else sees a short explanation instead of screens that fail, and Lumara carries on by itself when it ends. Needs the Lumara Companion plugin.
- **Ratings and where to watch:** A title's page shows scores from IMDb, Rotten Tomatoes, Metacritic, Letterboxd and TMDB, and which services stream, rent or sell it in your country, when the admin has added MDBList or TMDB to the Lumara Companion plugin. Your device never contacts those services.
- **Bookmarks row:** Home has a Bookmarks row with your saved moments, newest first; choosing one plays from that moment.
- **Remove from Continue watching:** Take a film or show out of Continue watching and Next up from its page without losing your progress. Playing it again brings it back, and Settings lists what you removed.
- **Sign-in screen:** Shows the server's own logo, name and message when the admin has set them, and the people the server lists, with their pictures, so you can pick yourself instead of typing your name.
- **Poster tags:** Posters can also show the audio format (Atmos, DTS:X, TrueHD, 7.1 or 5.1), and the tags can sit in the top or bottom corner.
- **Title actions:** A More button on every title page, and right-click, long press or the Menu key on any poster, opens a menu to mark watched, favorite, add to a playlist or collection, and for admins to identify, refresh, edit or delete the title.
- **Collections and playlists:** Collections and playlists have their own pages, and you can create them, add titles and remove titles from inside Lumara.
- **Libraries:** Libraries can be sorted (title, date added, release date, rating, length, last watched or shuffle), filtered by watched state, genre and decade, and jumped through by letter; each library remembers your choice on that device.
- **Title pages:** Genres, studios and cast members are links to pages listing everything else of theirs in your libraries, and films and shows show their extras and a More like this row.
- **Play all:** Collections and playlists have Play all and Shuffle, Up next plays the next title in the list, and playlist entries can be moved up and down.
- **Music:** Music libraries show albums and artists, and albums list their tracks (choose one to play the album from there).
- **Shows:** Show and season posters show how many episodes you have left to watch.
- **Quick Connect:** You can approve a Quick Connect code from another device on the Accounts screen, so it signs in as you without a password.
- **Chapters:** The player has a Chapters menu with scene stills, chapter starts are marked on the progress bar, and title pages show a Scenes row you can start from.
- **Versions:** When a title comes as several files (4K and 1080p, or a longer cut), its page lets you choose which one plays.
- **Music:** Music keeps playing while you browse, with a mini player at the bottom of every screen, a Now playing screen with the queue, and the remote's play/pause key working anywhere.
- **Live TV:** Live TV libraries have a channel guide, channel tiles with what's on now, recordings and a list of scheduled recordings; watching a channel shows what's on and a channel list in the player, and programmes can be recorded once or as a series.
- **Episode pictures:** A new Home setting chooses whether episodes in rows like Continue watching and Next up show their own still or the show's artwork.
- **Spotlight:** The Home banner picks a fresh mix of new and random titles each time Home opens, and a setting can keep it to the newest additions or make it fully random.
- **Discover and request:** With Seerr behind the Lumara Companion plugin, a Discover screen shows trending, popular and upcoming films and shows and lets you browse by genre. Any title can be requested from its page, whole or by season and in 4K where your Seerr account allows, without signing in to Seerr.
- **Search:** Search also lists titles that aren't in your library, ready to request. Add a year ("Dune 1984") to find that year's title.
- **Requests screen:** Follow your requests and their download progress; people who manage requests can approve, decline or remove them. Your request limit shows when Seerr sets one.
- **Downloads:** A Downloads tab shows what's downloading with progress, size left and time left, refreshed every few seconds. Admins see everything, including qBittorrent and SABnzbd, with speeds and the reason a download is stuck.
- **Calendar:** Upcoming episodes, film releases (cinema, digital, disc) and albums from Sonarr, Radarr, Lidarr and Shoko, as a list, a week or a month.
- **Watchlist:** Add films and shows to your watchlist from their page, including ones you don't have yet. It can sit on Home and stays in step with your Seerr watchlist.
- **Report a problem:** Report a picture, sound or subtitle problem with a film, season or episode from its page, follow the replies on the Requests screen, and admins can mark it fixed.
- **Request more:** A show's page offers Request more when there are seasons the library doesn't have, and lets you request the next season automatically when you finish one (when the admin allows it).
- **Tools for admins:** A title's page shows what Radarr or Sonarr and Bazarr know about it, with buttons to search for a release or missing subtitles and links to the apps. The Server page has an Apps tab with the apps' health, failing indexers, most watched lists, Seerr accounts and copying *arr tags.
- **Recommendations:** Home has three new rows built from what you watch on this device: Recommended for you (each poster says why, like "You like Drama"), Because you watched, and Your kind of evening, which changes with the time of day. They learn from films and shows you finish, stop early, favorite, rate or linger on, and appear once there's enough to go on. Everything stays on the device and is never sent to your server or anyone else. Settings > Privacy shows what it has learned and lets you pause it, turn it off, choose how long it remembers, forget single titles or erase it.
- **Volume:** The player on computers has a mute button and a volume slider. Drag or click it, scroll over it, or press 0 and 9; the next video starts at the same volume.
- **Button labels:** Pointing at a player button, or moving to it with the keyboard, shows what it does and its shortcut key, such as "Subtitles (C)".
- **Home row order:** Drag rows by their handle in Settings > Home screen to reorder them, and click Shown or Hidden to switch a row. The remote and keyboard controls work as before.
- **Identify with posters:** Identify results show each match's poster, so similar titles are easy to tell apart. Needs the Lumara Companion plugin; posters load through your server.
- **Stay signed in without HTTPS:** When your server's address starts with http://, the sign-in screen offers "Keep me signed in on this device". It saves the sign-in unencrypted in the browser, so it's off unless you tick it, and Settings > Privacy can forget it.
- **About:** Settings > About shows the Lumara version, the Companion plugin version and the server's Jellyfin version.
- **Jellyfin dashboard:** Admins can open the standard Jellyfin dashboard from the Server page.
- **Server overview:** Admins get an Overview on the Server screen with the server's version and platform, each drive's free space and the folders on it, what's playing, the latest activity, and Restart and Shut down buttons that ask first.
- **Scheduled tasks:** The Server screen lists the server's scheduled tasks by group, with how each last run went and how long it took, when it runs on its own, live progress, and Run now and Stop.
- **Server logs:** Admins can read the server's log files in Lumara, with search, a warnings-and-errors filter, newest first and line wrapping. Sign-in tokens, keys, server addresses and user names are hidden.
- **Plugins:** Admins can see installed plugins, turn them on or off, remove them, update them and open their settings, install new ones from a searchable catalogue, and add or remove plugin repositories, with a warning for anything outside the Jellyfin repository. A banner offers a restart when the server needs one.
- **Settings on every device:** With the Lumara Companion plugin, your settings are saved on your server and follow you to Lumara on your other devices. Volume, motion, streaming quality and recommendations stay on each device. Turn it off in Settings > Privacy.
- **Server defaults:** Admins can make their own Lumara settings the starting point for everyone on the server from the Server screen's Defaults tab, remove single defaults, and apply them to everyone who changed those settings.
- **Users, devices and API keys:** Admins can manage the server's accounts from Lumara's Server screen: add and delete users, rename them, set or remove passwords, and choose what each person can use (libraries, playback and conversion, downloads, deleting media, live TV, SyncPlay, rating limits, hidden tags, the hours they can sign in and a lock after wrong passwords). Lumara won't let an admin lock themselves or the last administrator out. The Devices tab lists every device that has signed in, with renaming and removing (which signs it out), and API keys can be created, copied once and revoked.
- **Libraries, playback, networking and backups:** The Server screen now covers the rest of the server's setup. Admins can add, rename and remove libraries, pick their folders from the server's disk, scan one or all of them, and set each library's options (metadata language, downloaders and artwork sources in order, NFO files, previews, subtitles, loudness, intro detection). The Playback tab sets hardware acceleration with only the options that hardware has, tone mapping, quality, server load, the conversion folder, resume rules and the speed limit outside the home network. Networking covers ports, HTTPS, remote access, the address filter, proxies and home networks, with a warning before any change that could cut people off. Backups can be made and restored on Jellyfin 10.11 and later.
- **Automatic theme:** The theme now follows your device's light or dark setting by default and switches with it straight away. TVs, which have no such setting, stay dark. Choosing Dark, OLED black or Light keeps that choice.
- **Update checks:** Settings > About can check whether a newer Lumara is available, and admins can update the Companion plugin there or let the server install updates automatically. Nothing is checked until you press Check for updates or turn on automatic checks.
- **Player extras:** Hold Right (or press and hold the picture) to play at double speed until you let go. Shift+1 to Shift+9 jump to 10 % to 90 % of the title, comma and full stop step one frame back or forward while paused, and a picture-in-picture button (P) appears in browsers that have it.
- **Subtitle style:** Settings > Playback adds subtitle font, color and position, with a preview that shows your choices straight away. Raised subtitles still move above the controls when they show.
- **Search by type:** Search now also finds people, collections, artists, albums, songs and live TV channels, each in its own row. On computers and phones, chips above the results narrow the search to one type. A song opens its album.
- **Pick something:** A Pick something button in each library chooses a random title from what you're looking at, filters included, and Home has a Pick something to watch tile that picks an unwatched film or show. Play it, open it, or pick again.
- **Discover:** Browse what's on Netflix, HBO, Disney+ and other networks, or from studios like Pixar and A24, and open everything from a title's network or studio on its page.
- **Awards:** Title pages show Oscar wins and award nominations when your server has OMDb set up.
- **Sign-in banner:** The sign-in screen shows the picture your admin chose behind the form.
- **Watching now:** When your admin turns it on, Home shows who on the server is watching what, with names and titles only. You can hide your own viewing in Settings > Privacy.
- **Kid profiles:** Mark an account as a kid profile on a device. It hides Settings, Discover, Requests and the Server screen, and asks for a PIN, kept on that device, before switching profiles or signing out.
- **List rows:** Admins can add Home rows from public MDBList and TMDB lists in Server > Household. Everyone sees the titles from each list that they have, in the list's order, and can move or hide the rows in Settings > Home screen.
- **Notifications:** A bell in the top bar collects new titles, changes to your requests, messages from your server and, for admins, requests waiting for approval and failed tasks, with a quiet note as each arrives. Choose which in Settings > Notifications.

### Improvements

- **Licenses:** The download now includes the license of every library built into Lumara Web.
- **Older TVs:** Lumara is built to run on 2020 LG and Samsung TVs, with a lighter glass effect where live blur isn't available.
- **Artwork:** Posters and banners load at the size your screen needs and show a soft color preview straight away, so rows never flash empty.
- **Privacy:** Your sign-in is kept encrypted on the device, your password is never saved, and Lumara only ever talks to servers you added.
- **Motion:** Lumara now picks how much animation your device can draw smoothly (Lite, Standard, Cinematic or Cinematic+) and steps down by itself if frames start dropping. Cinematic adds slowly drifting banners and a softer focus spring. Your old Motion choice carries over.
- **Image quality:** Choose Data saver for slow connections, High for extra-sharp artwork, or Original for full-size images.
- **Settings with a mouse or touch:** Pick options directly instead of cycling through them: short choices show as buttons, longer ones open a list, accent colors are clickable, and sliders can be dragged.
- **Player controls:** The controls float over the picture with only a light shade behind them, and secondary buttons stay dimmed until you point at them, so less of the film is covered.
- **Up next:** The next-episode card shows the episode's picture.
- **Libraries:** Scrolling with a mouse or finger loads more titles as you go, and the bottom of the page says how many are showing and when more are loading.
- **Full screen:** The player opens in full screen (a Playback setting turns this off).
- **Episode pictures:** Episode cards show each episode's own picture instead of the show's artwork repeated.
- **Seen by the server:** Lumara now shows up in the server's list of active devices as soon as it connects, not only while something plays.
- **Spoiler Guard:** Guest stars are hidden too on episodes you haven't watched, until you choose Show summary.
- **Server colors:** If the admin picked an accent color, Lumara uses it until you choose your own.
- **Home and title pages:** The banner artwork no longer sits in a box; it fades into the background at the top and bottom.
- **Open source:** Lumara is now open source under the Mozilla Public License 2.0, so anyone can read, build and change its code. The Lumara name and logo stay reserved for official builds.
- **New logo:** Lumara has its own logo. The full logo shows while Lumara starts and signs you back in to your server, and the L mark sits in the top bar and on the browser tab and home-screen icon.
- **High contrast:** Until you change the switch, high contrast follows your device's contrast setting, including Windows high contrast.
- **Connection trouble:** When the server stops answering, a bar says so and counts down to the next try, and what's on screen stays. After 15 seconds a full screen offers Try again or Switch account, and Lumara carries on by itself when the server is back. Videos pause while the connection is gone and resume after.
- **Signed out elsewhere:** If the server stops accepting this device's sign-in, Lumara asks you to sign in again with your name filled in, then takes you back to the screen you were on.
- **Videos that won't play:** The player says why (a damaged file, a format this device can't play, a dropped stream), shows the details, and offers a converted stream when that could help.
- **Slow servers:** Loading screens say when the server is taking its time, and offer Try again after a while.
- **Dates and numbers:** Dates, times and decimals follow your device's language and region, so a 24-hour clock shows 23:59 and a German device shows "1. Juni 2012" and "5,5".
- **Screen readers:** The player says when playback pauses or carries on.
- **Clock:** The clock, the calendar and "ends at" times use 12-hour or 24-hour time, whichever your device is set to.
- **Readability:** Help text, dates and other small print are darker on the Light theme and brighter on the dark ones.
- **Phones:** Libraries fill the width of the screen with three posters a row, and tabs, switches, sliders and buttons are large enough for a finger.
- **Player menus:** The subtitle and audio lists open on the track that's playing.

### Fixes

- **HDR and Dolby Vision:** HDR titles now play their original video on screens without HDR, with the browser adapting the picture, instead of waiting on the server to convert it (often slower than real time). A new playback setting switches back to server conversion.
- **Converted streams:** Streams the server repackages or converts now always go through Lumara's own HLS player, which fixes HEVC and Dolby Vision streams that never started in Chrome.
- **Loading:** A spinner shows while a stream is starting, instead of a play button over a black screen.
- **Full screen on iPhone and iPad:** The full screen button works in Safari on iPhone and iPad.
- **HDR and Dolby Vision:** When only the sound needs converting, the original picture is kept. Lumara used to pick the server's converted H.264 copy for some films.
- **Episodes:** Opening an episode from a show's page now shows that episode instead of staying on the show.
- **Focus glow:** The glow around a focused poster now follows its rounded corners instead of boxing in the title underneath.
- **Keys after a click:** The remote and keyboard keep working after clicking an empty part of the screen, instead of doing nothing until the next click.
- **Scrub bar:** Pointing at the scrub bar no longer stretches it and its handle out of shape.
- **Skip and up next:** The Skip button and the next-episode card always sit above the controls instead of behind them, and subtitles move up out of the way too.
- **Hover:** With a mouse, the glow follows the pointer and goes away when the pointer leaves, including right after using the keyboard.
- **Converted streams:** Leaving while a converted stream is still loading now stops the conversion on the server, without moving your resume point.
- **Resuming converted films:** Resuming partway through a film the server converts waits for the server instead of failing after 10 seconds.
- **Audio tracks:** The audio button is always in the player, even when there's only one track to show.
- **Light theme:** The white accent color swatch is visible on the light background.
- **Resume points:** Leaving the player with the back button saves where you stopped again. It had been saving the place you started from.
- **Phones:** The top bar fits on narrow screens, so the account button no longer slides off the edge.
- **Buttons:** Buttons that can't be used yet, like Save before you pick a rating, look dimmed and do nothing when pressed.
- **Going back:** The browser's Back button and a mouse's back button now step back through Lumara's screens (closing an open menu first), and the Accounts screen has a Done button; clicking your name again also goes back.
- **Resume points:** Leaving the player now refreshes the page you return to once the server has saved your place, so it no longer shows Play instead of Resume after a converted stream.
- **Chapters:** On servers without chapter pictures, the Chapters menu lists names and times without empty boxes.
- **Hide, Spoiler Guard and bookmarks:** Changes made from a poster's menu are now saved to the server, so a hidden title no longer comes back after a reload.
- **Favorites:** "Favorites" is now spelled the same way everywhere in Lumara, including the title menu and library filters.
- **Scrub bar dragging:** Dragging the scrub bar now moves the handle with your mouse or finger and jumps there when you let go, in films and in music.
- **Scrub bar box:** Pointing at the scrub bar no longer draws a box around it; the handle shows the focus instead.
- **Standard app choice:** "Use the standard Jellyfin app" now lasts until the browser closes instead of a whole year, and sits as a small link under the sign-in form, so one click no longer keeps a browser on the standard app. Settings > About has the long-lasting switch.
- **Screen readers:** Choices and switches now say "checked" or "selected" instead of "current page", so it's clear which option is on.
- **Settings switches:** Screen readers now announce each settings switch as one switch with its on/off state, instead of a button with a separate switch inside.
- **Recently added:** The Recently added movies, shows and music rows on Home now cover every library of that kind, not just the first one, so a server with an extra (or empty) film library no longer hides the row.
- **Libraries:** Going straight from one library to another now shows the new library instead of the old one.
- **Title pages:** Long overviews show four lines with a More link, and very long titles stop at three lines, so Play stays on screen on a TV.
- **TV focus:** Title, album and person pages open with Play (or the page's main action) focused on TVs instead of the account button, and Settings focuses the section you opened.
- **Missing artwork:** Cards without a poster show the title, and people without a photo show their initials, instead of an empty box.
- **Backdrops:** A title without a backdrop shows the plain background instead of the previous title's picture.
- **Player:** The player's title and controls stay light on dark in the Light theme, where they were hard to read over the video.
- **Phones:** The Server tabs and the Settings sections are one row you scroll sideways, the search type chips sit under the search field, and title pages shade the artwork evenly so the text stays readable.
- **TV:** No scrollbar down the right edge on TVs, and the unwatched-episode count on posters is larger.
- **Screen readers:** Accent colors are read by name (Amber, Coral, Gold and so on) instead of their color codes.
- **Big screens:** Title and Home backdrops are fetched at the size of the screen, so they stay sharp on 1440p and 4K monitors and 4K TVs, and phones download smaller ones.
- **Icons:** The heart, + and more icons sit exactly in the middle of their round buttons, and the account picture is centered in its chip on phones.
- **Phone settings:** Every choice in Settings is a dropdown on phones and tablets, and the Home screen rows have a switch to show or hide each one.
- **Libraries on TV:** Opening a library, genre or studio starts on the first title instead of the sort button.
- **Phone title pages:** Play, Mark watched and the round buttons fit on one line.
- **Accounts:** Switching accounts while a hidden title, bookmark or Spoiler Guard change is still saving can no longer show the first account's lists on the second.
- **Subtitles:** Turning subtitles off, or switching tracks, while one is still loading no longer leaves the old one on screen. Lumara also says when subtitles are loading, and when they can't be loaded.
- **Remote navigation:** Up and Down no longer skip a row, and Left and Right stay in the row you're on.
- **Player:** The Skip and Up next buttons no longer move when the controls hide.
- **Episode pages:** The episode's title now shows under the show's logo.
- **Watched titles:** Posters of watched titles no longer show a full progress bar next to the check mark.
- **Phones:** The Sign in button at the top is no longer blank.
- **Screen readers:** The countdown to the next connection attempt is no longer read out every second.
