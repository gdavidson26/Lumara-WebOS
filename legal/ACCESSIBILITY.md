# Lumara Accessibility Statement

**Statement date:** December 25, 2026

Lumara is a free, open-source project made and maintained by one independent developer (the
"Lumara project", "we"). There's no company behind it.

---

## Our aim

Everyone who can use their TV, phone, tablet or web browser should be able to use Lumara:
people who use screen readers, people with low vision or colour blindness, people who are
deaf or hard of hearing, people who find motion uncomfortable, and people who can only use a
remote or a keyboard. Accessibility is a design requirement for every screen, not an add-on.

## Where things stand

Lumara is **still in development** and has not had a formal accessibility audit. The list
below describes what Lumara is designed to do and what we check before each release. When a
feature isn't available on a platform yet, the [known limitations](#known-limitations)
section says so. We'll update this statement after each major release.

## What Lumara does

### Moving around

- Everything can be reached with a TV remote's arrow keys, a keyboard or a game controller.
  No action needs a mouse, pointer, touch gesture or long press, and nothing is shown only on
  hover.
- The selected item is always clearly highlighted, with an outline and glow that meet
  contrast requirements, and the highlight never disappears.
- The Back button always works and focus is never trapped.
- On phones and tablets, every action that uses a gesture also has a button.

### Screen readers

- Interactive elements have labels and roles for screen readers.
- On Android, Lumara works with TalkBack.
- In Lumara Web, the same labels and roles are available to desktop and mobile screen
  readers such as NVDA, JAWS, VoiceOver and Narrator.
- On TVs, Lumara exposes the same information to the TV's built-in screen reader: Audio
  Guidance on LG webOS, Voice Guide on Samsung Tizen and VoiceView on Fire TV. How much is
  read out depends on the TV model and its software (see
  [known limitations](#known-limitations)).

### Seeing the screen

- Text sizes follow a fixed scale with a minimum size chosen for reading from across the
  room, and you can make text larger in Settings. On Android, Lumara also follows the
  system font size, and in Lumara Web it follows your browser's zoom and text size.
- A high-contrast mode increases contrast and removes translucent effects.
- You can turn off the translucent "glass" effect entirely and use solid backgrounds, which
  some people find easier to read.
- Colour is never the only way information is shown. For example, a watched item also has a
  check mark, not just a coloured bar.
- We aim for at least 4.5:1 contrast for normal text and 3:1 for large text, icons and the
  focus highlight.

### Motion

- Lumara follows the system's reduce-motion setting where the platform provides one, and has
  its own reduce-motion option in Settings.
- With reduce motion on, animations are replaced with simple fades or removed.
- Nothing flashes more than three times a second in Lumara's own interface.

### Subtitles, captions and audio

- Lumara shows all subtitle tracks your server provides, including tracks for the deaf and
  hard of hearing (SDH) and forced subtitles, and labels them as such when the server does.
- Subtitles are drawn on your device, so you can change their size, colour, background,
  outline and position. You can also override the styling built into some subtitle files to
  make them easier to read.
- Audio description tracks are listed and labelled when your server marks them, and you can
  set Lumara to choose them automatically.
- Lumara can remember your preferred audio and subtitle languages.

### Time limits

- Nothing in Lumara requires you to act within a time limit. Countdowns, such as playing the
  next episode automatically or the "Skip intro" button disappearing, can be lengthened or
  turned off in Settings.

## Standards we use

We use the [Web Content Accessibility Guidelines (WCAG) 2.2](https://www.w3.org/TR/WCAG22/)
at Level AA as our reference, applied to TV and mobile apps following the W3C's guidance on
[applying WCAG to non-web software (WCAG2ICT)](https://www.w3.org/TR/wcag2ict-22/). For the
European Union, we also refer to the harmonised standard EN 301 549. We also follow the
accessibility guidelines of each platform: Android, LG webOS, Samsung Tizen and Fire TV.
Lumara Web is checked against WCAG 2.2 AA directly.

## How we check

- Automated accessibility checks on every screen as part of the project's tests.
- Manual testing with only a remote control or keyboard.
- Manual testing with TalkBack on Android, with the screen readers of the LG and Samsung TVs
  we test on, and with at least one desktop screen reader for Lumara Web.
- Checking each screen with larger text, high contrast, reduced motion and the glass effect
  turned off.

## Known limitations

- **Content details come from your server.** Lumara can only read out what your server
  provides. Artwork has no text descriptions, so Lumara reads the title instead. Missing or
  incorrect titles, descriptions or track labels on the server will be missing or incorrect
  in Lumara too.
- **TV screen readers vary.** Some TV models and older software versions read out less than
  others, or ignore some labels. We test on a small number of LG and Samsung TVs and can't
  cover every model.
- **Older TVs.** On 2020 TVs, some visual effects are simplified for performance. This
  doesn't affect the accessibility features above.
- **Fire TV Vega OS** support is new, and screen reader support there hasn't been tested yet.
- **The Companion plugin settings page** appears inside the Jellyfin or Emby dashboard, so its
  accessibility partly depends on that dashboard.
- **Subtitles styled by their authors** (for example, many anime subtitles in ASS format) may
  use small or low-contrast text. Turn off **Styled subtitles** in Settings to show them in
  your own size and background instead.

We'll update this list as we fix these or find new problems.

## Tell us about a problem

If something in Lumara is hard or impossible for you to use, please tell us. You can:

- open an issue in the Lumara repository you got the app from on GitHub (for Lumara Web,
  [gdavidson26/Lumara-Companion-Jellyfin](https://github.com/gdavidson26/Lumara-Companion-Jellyfin)) and add the "accessibility" label.

It helps to include your device and model, the Lumara version, any assistive technology you
use, and what happened. Lumara is made by one developer, so replies may take a while, but we aim to reply within 10 working days, and we treat accessibility
problems that block someone from using a feature as high-priority bugs.

If you need this statement or other Lumara documents in a different format, ask and we'll
do our best to provide it.
