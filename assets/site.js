/* railplan landing page. The page works without this file; it only adds comfort. */
(function () {
  "use strict";

  var root = document.documentElement;
  var device = root.dataset.device; // "mac", "windows", "linux", "phone" or undefined, set in <head>
  var calm = matchMedia("(prefers-reduced-motion: reduce)");
  var saveData = !!(navigator.connection && navigator.connection.saveData);
  var $ = function (sel, from) { return (from || document).querySelector(sel); };
  var $$ = function (sel, from) { return Array.from((from || document).querySelectorAll(sel)); };

  /* ---------- Language link: remember the choice, keep the section ---------- */

  $$("[data-lang-link]").forEach(function (a) {
    a.addEventListener("click", function () {
      try { localStorage.setItem("railplan-lang", a.hreflang); } catch (e) { /* private browsing */ }
      a.href = a.getAttribute("href").split("#")[0] + location.hash;
    });
  });

  /* ---------- Download buttons ---------- */

  var rows = $$(".systems > li");
  var own = rows.find(function (li) { return li.dataset.system === device; });

  if (own) {
    own.parentNode.prepend(own);
    $(".tag", own).hidden = false;
    $(".btn", own).classList.add("btn-main");
    $("#install-" + device).open = true;
    // The address comes from the download list, so a release changes it in one place only.
    $$("[data-main]").forEach(function (a) {
      a.href = $(".btn", own).href;
      a.dataset.help = device;
    });
  }

  // The download starts by itself; we only bring the matching help into view.
  document.addEventListener("click", function (e) {
    var a = e.target.closest("a[data-help]");
    if (!a) return;
    var help = $("#install-" + a.dataset.help);
    help.open = true;
    setTimeout(function () {
      $("#first-time").scrollIntoView({ behavior: calm.matches ? "auto" : "smooth", block: "start" });
    }, 50);
  });

  /* ---------- Phone: send the link to a computer ---------- */

  if (device === "phone") {
    $$("[data-main]").forEach(function (a) {
      a.setAttribute("role", "button");
      a.addEventListener("click", function (e) { e.preventDefault(); send(a); });
      a.addEventListener("keydown", function (e) { if (e.key === " ") { e.preventDefault(); a.click(); } });
    });
  }

  // The only place that opens another program. Tests replace HTMLAnchorElement.prototype.click.
  function openMail(address) {
    var a = document.createElement("a");
    a.href = address;
    a.click();
  }

  function send(a) {
    var url = $("link[rel=canonical]").href;
    var words = $("#send-words").dataset;
    var copy = function () {
      var mail = function () {
        openMail("mailto:?subject=" + encodeURIComponent(words.subject) +
          "&body=" + encodeURIComponent(words.body.replace("{url}", url)));
      };
      if (!navigator.clipboard) return mail();
      navigator.clipboard.writeText(url).then(function () {
        a.parentNode.querySelector(".said").textContent = words.copied;
      }, mail);
    };
    if (!navigator.share) return copy();
    navigator.share({ title: words.subject, url: url }).catch(function (err) {
      if (err.name !== "AbortError") copy(); // AbortError: the visitor closed the share sheet
    });
  }

  /* ---------- Loops: play when visible, one pause button each ---------- */

  function label(button, on) {
    var text = on ? button.dataset.pause : button.dataset.play;
    button.dataset.on = on;
    button.setAttribute("aria-label", text);
    button.title = text;
  }

  $$("[data-loop]").forEach(function (box) {
    var button = $(".toggle", box);
    var video = null;
    var wanted = !(calm.matches || saveData);
    var visible = false;

    function apply() {
      label(button, wanted);
      if (wanted && visible && !video) {
        video = document.createElement("video");
        video.muted = video.loop = video.playsInline = true;
        video.setAttribute("aria-hidden", "true");
        video.tabIndex = -1;
        video.src = box.dataset.loop;
        video.addEventListener("playing", function () { box.classList.add("playing"); });
        $("img", box).after(video);
      }
      if (!video) return;
      if (wanted && visible) {
        video.play().catch(function (err) {
          if (err.name === "NotAllowedError") { wanted = false; label(button, false); } // battery saver
        });
      } else {
        video.pause();
      }
    }

    button.addEventListener("click", function () { wanted = !wanted; visible = true; apply(); });
    calm.addEventListener("change", function () { if (calm.matches) { wanted = false; apply(); } });
    label(button, wanted);
    afterLoad(function () {
      new IntersectionObserver(function (seen) {
        visible = seen[seen.length - 1].isIntersecting;
        apply();
      }, { threshold: 0.15 }).observe(box);
    });
  });

  function afterLoad(fn) {
    if (document.readyState === "complete") fn(); else addEventListener("load", fn);
  }

  /* ---------- Film ---------- */

  var film = $(".film video");
  var playButton = $(".play");
  film.controls = false; // the player's own bar would hide the picture; it comes back on play
  playButton.addEventListener("click", function () {
    film.controls = true;
    film.play();
    film.focus({ preventScroll: true });
    playButton.remove();
  });

  /* ---------- Lay the oval ---------- */

  var game = $(".game");
  (function () {
    var pieces = $$(".piece", game);
    var svg = $(".table svg", game);
    var dot = $(".g-dot", game);
    var lay = $("[data-lay]", game);
    var again = $("[data-again]", game);
    var status = $(".status", game);
    var title = $(".game-done h3", game);
    var toggle = $(".toggle", game);
    var loop = $("#oval-loop");
    var cars = $$(".g-train > g", game);
    var length = loop.getTotalLength();
    var LAP = 7000, SPACING = 58, HALF = 17, START = 190;
    var laid, position, speed, running, visible = false, frame = 0, last = 0;

    function show() {
      var done = laid === pieces.length;
      game.classList.toggle("done", done);
      pieces.forEach(function (p, i) {
        p.classList.toggle("laid", i < laid);
        p.classList.toggle("next", i === laid);
      });
      svg.setAttribute("aria-label", done ? svg.dataset.done : svg.dataset.during.replace("{n}", laid));
      status.textContent = done ? "" : status.dataset.text.replace("{n}", laid);
      if (!done) {
        var end = $("path", pieces[laid - 1]);
        var p = end.getPointAtLength(end.getTotalLength());
        dot.setAttribute("transform", "translate(" + p.x + " " + p.y + ")");
        dot.replaceWith(dot = dot.cloneNode(true)); // starts the pulse again
      }
    }

    function next() {
      if (laid === pieces.length) return;
      laid += 1;
      show();
      pieces[laid - 1].classList.add("slide");
      if (laid < pieces.length) return;
      title.focus({ preventScroll: true }); // the button is gone: keep the reader at the same place
      position = START;
      speed = 0;
      run(!calm.matches);
    }

    function restart(focus) {
      laid = 1;
      run(false);
      pieces.forEach(function (p) { p.classList.remove("slide"); });
      show();
      if (focus) lay.focus({ preventScroll: true });
    }

    function run(on) {
      running = on;
      label(toggle, on);
      wake();
    }

    function wake() {
      if (running && visible && !frame) { last = 0; frame = requestAnimationFrame(step); }
    }

    function step(now) {
      frame = 0;
      if (!running || !visible) return;
      var dt = last ? Math.min(now - last, 50) : 0;
      last = now;
      speed = Math.min(1, speed + dt / 1600); // the train gathers speed
      position = (position + speed * dt * length / LAP) % length;
      place();
      frame = requestAnimationFrame(step);
    }

    function at(s) { return loop.getPointAtLength((s + length) % length); }

    function place() {
      cars.forEach(function (car, i) {
        var middle = position - i * SPACING;
        var front = at(middle + HALF), back = at(middle - HALF);
        var angle = Math.atan2(front.y - back.y, front.x - back.x) * 180 / Math.PI;
        car.setAttribute("transform", "translate(" + (front.x + back.x) / 2 + " " + (front.y + back.y) / 2 + ") rotate(" + angle + ")");
      });
    }

    lay.addEventListener("click", next);
    again.addEventListener("click", function () { restart(true); });
    toggle.addEventListener("click", function (e) { e.stopPropagation(); run(!running); });
    $(".table", game).addEventListener("click", next);
    new IntersectionObserver(function (seen) {
      visible = seen[seen.length - 1].isIntersecting;
      wake();
    }).observe(svg);
    position = START;
    restart(false);
    place();
  })();

  /* ---------- Departures board: one flip on first view ---------- */

  var flip = new IntersectionObserver(function (seen) {
    if (!seen[seen.length - 1].isIntersecting) return;
    $(".board").classList.add("flip");
    flip.disconnect();
  }, { threshold: 0.4 });
  flip.observe($(".board"));

  /* ---------- Locomotive on the line ---------- */

  var line = $(".line");
  var loco = $(".loco");
  var wide = matchMedia("(min-width: 1100px)");
  var waiting = false;

  function drive() {
    waiting = false;
    var on = wide.matches && !calm.matches;
    loco.classList.toggle("on", on);
    if (!on) return;
    var room = root.scrollHeight - innerHeight;
    var way = line.offsetHeight - 28 - 80;
    var part = room > 0 ? Math.min(1, Math.max(0, scrollY / room)) : 0;
    loco.style.transform = "translateY(" + Math.round(part * way) + "px)";
  }
  function plan() { if (!waiting) { waiting = true; requestAnimationFrame(drive); } }
  addEventListener("scroll", plan, { passive: true });
  addEventListener("resize", plan);
  calm.addEventListener("change", plan);
  new ResizeObserver(plan).observe(document.body);
})();
