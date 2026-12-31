//! Reads another plugin's settings page without running it, for the form
//! Lumara builds where that page can't be shown (TVs; see
//! `lumara_core::admin::plugin_settings`).
//!
//! `DOMParser` documents are inert: their scripts never run and their images
//! and styles are never fetched. Only plain text leaves this module; none of
//! the page's markup is ever put on screen.

/// The page's inputs, headings and scripts, as the JSON of a
/// `lumara_core::admin::plugin_settings::PageOutline`. `None` off the web, or
/// when the browser can't read the page.
pub fn outline(html: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        web::lm_plugin_outline(html)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = html;
        None
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(inline_js = r#"
// Pages may use the standard app's dictionary: "${LabelMaxItems}". Lumara
// doesn't have it, and the names say nearly the same ("Max items").
function wordsOf(key) {
  if (/Help$/.test(key)) return '';
  var words = key.replace(/^(Label|Header|Option|Button|Title)(?=[A-Z])/, '')
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2').toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

function textOf(el) {
  if (!el) return '';
  var copy = el.cloneNode(true);
  copy.querySelectorAll('input,select,textarea,button,script,style,svg,.fieldDescription,.material-icons,.md-icon')
    .forEach(function (e) { e.remove(); });
  return clean(copy.textContent);
}

function clean(s) {
  return String(s || '').replace(/\s+/g, ' ').trim();
}

export function lm_plugin_outline(html) {
  try {
    // Some pages keep their script in a comment, as the standard app allows.
    var source = html.replace(/<!--\s*(<script[\s\S]*?<\/script>)\s*-->/gi, '$1')
      .replace(/\$\{(\w+)\}/g, function (_, key) { return wordsOf(key); });
    var doc = new DOMParser().parseFromString(source, 'text/html');
    var page = doc.querySelector('[data-role="page"]') || doc.body;
    var BOX = '.inputContainer,.checkboxContainer,.selectContainer,.textareaContainer,.inputContainer-withDescription';
    var section = '';
    var fields = [];

    function label(el) {
      var own = el.id && Array.prototype.find.call(page.querySelectorAll('label[for]'),
        function (l) { return l.getAttribute('for') === el.id; });
      var before = el.previousElementSibling;
      return textOf(own) || textOf(el.closest('label')) || clean(el.getAttribute('label')) ||
        clean(el.getAttribute('aria-label')) || (before && before.tagName === 'LABEL' ? textOf(before) : '');
    }

    function help(el) {
      var box = el.closest(BOX);
      if (box) {
        // A box around several inputs describes none of them in particular.
        var inside = box.querySelectorAll('.fieldDescription');
        if (inside.length === 1 && box.querySelectorAll('input,select,textarea').length === 1) return clean(inside[0].textContent);
      }
      var from = [el, el.closest('label'), box];
      for (var i = 0; i < from.length; i++) {
        var next = from[i] && from[i].nextElementSibling;
        if (next && next.classList.contains('fieldDescription')) return clean(next.textContent);
      }
      return '';
    }

    page.querySelectorAll('h1,h2,h3,h4,h5,legend,summary,.sectionTitle,[is="emby-collapse"],input,select,textarea').forEach(function (el) {
      var tag = el.tagName;
      if (tag !== 'INPUT' && tag !== 'SELECT' && tag !== 'TEXTAREA') {
        var title = tag !== 'DIV' || !el.hasAttribute('title') ? textOf(el) : clean(el.getAttribute('title'));
        if (el.getAttribute('is') === 'emby-collapse') title = clean(el.getAttribute('title'));
        if (title && title.length <= 80 && !el.closest('.fieldDescription')) section = title.replace(/:$/, '');
        return;
      }
      var kind = tag === 'INPUT' ? (el.getAttribute('type') || 'text').toLowerCase() : tag.toLowerCase();
      if (/^(hidden|submit|button|reset|file|image|radio)$/.test(kind)) return;
      fields.push({
        section: section,
        id: el.id || '',
        name: el.getAttribute('name') || '',
        kind: kind,
        label: label(el).replace(/\s*:$/, ''),
        help: help(el),
        min: el.getAttribute('min') || '',
        max: el.getAttribute('max') || '',
        step: el.getAttribute('step') || '',
        options: tag !== 'SELECT' ? [] : Array.prototype.map.call(el.options, function (o) {
          return [o.getAttribute('value') === null ? clean(o.textContent) : o.value, clean(o.textContent)];
        })
      });
    });

    var script = [];
    var scripts = [];
    function named(address) {
      var found = /configurationpage\?(?:.*&)?name=([^&"']+)/i.exec(address || '');
      if (found) scripts.push(decodeURIComponent(found[1]));
    }
    doc.querySelectorAll('script').forEach(function (s) {
      if (s.getAttribute('src')) named(s.getAttribute('src')); else script.push(s.textContent);
    });
    doc.querySelectorAll('[data-controller]').forEach(function (e) {
      var found = /^__plugin\/(.+)$/.exec(e.getAttribute('data-controller'));
      if (found) scripts.push(found[1]);
    });
    return JSON.stringify({ fields: fields, script: script.join('\n'), scripts: scripts });
  } catch (e) {
    return null;
  }
}
"#)]
    extern "C" {
        pub fn lm_plugin_outline(html: &str) -> Option<String>;
    }
}
