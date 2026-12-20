// SMS Bank landing page — small progressive enhancements (no dependencies).

(function () {
  "use strict";

  // --- Sticky nav shadow ---
  const nav = document.getElementById("nav");
  const onScroll = () => {
    if (window.scrollY > 10) nav.classList.add("scrolled");
    else nav.classList.remove("scrolled");
  };
  window.addEventListener("scroll", onScroll, { passive: true });
  onScroll();

  // --- Scroll reveal ---
  const revealEls = document.querySelectorAll(".reveal");
  if ("IntersectionObserver" in window) {
    const io = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add("visible");
            io.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.12 }
    );
    revealEls.forEach((el) => io.observe(el));
  } else {
    revealEls.forEach((el) => el.classList.add("visible"));
  }

  // --- Copy buttons ---
  document.querySelectorAll(".copy").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const text = btn.getAttribute("data-copy") || "";
      try {
        await navigator.clipboard.writeText(text);
      } catch (e) {
        // Fallback for non-secure contexts.
        const ta = document.createElement("textarea");
        ta.value = text;
        document.body.appendChild(ta);
        ta.select();
        try { document.execCommand("copy"); } catch (_) {}
        document.body.removeChild(ta);
      }
      const original = btn.textContent;
      btn.textContent = "تم النسخ ✓";
      btn.classList.add("done");
      setTimeout(() => {
        btn.textContent = original;
        btn.classList.remove("done");
      }, 1600);
    });
  });

  // --- Interactive SMS simulator (client-side, canned replies) ---
  const terminal = document.getElementById("terminal");
  const form = document.getElementById("sim-form");
  const input = document.getElementById("sim-input");

  const HELP = [
    "SMS Bank commands:",
    "  JOIN <name> <pin> - register",
    "  TRF <amount> <phone> <pin> - transfer",
    "  BAL <pin> - balance",
    "  STMT <pin> - statement",
    "  PIN <old> <new> - change PIN",
    "  CONFIRM <otp> - confirm a large transfer",
    "  HELP - this help",
  ].join("\n");

  // Canned replies that mirror the real engine's behaviour.
  function reply(cmd) {
    const text = cmd.trim();
    const upper = text.toUpperCase();
    if (upper === "HELP") return { kind: "ok", body: HELP };

    if (upper.startsWith("BAL ")) {
      const pin = text.split(/\s+/)[1];
      if (pin === "1234") return { kind: "ok", body: "Your balance is 2500.00 (+250700000001)." };
      return { kind: "err", body: "Invalid PIN." };
    }

    if (upper.startsWith("STMT ")) {
      const pin = text.split(/\s+/)[1];
      if (pin !== "1234") return { kind: "err", body: "Invalid PIN." };
      return {
        kind: "ok",
        body: [
          "Last 2 transactions for +250700000001:",
          "-2500.00 +250700000002 2026-12-20 12:34",
          "+5000.00 +000000000000 2026-12-20 12:30",
        ].join("\n"),
      };
    }

    if (upper.startsWith("TRF ")) {
      const parts = text.split(/\s+/);
      const amount = parts[1];
      const to = parts[2];
      const pin = parts[3];
      if (!amount || !to || !pin) {
        return { kind: "err", body: "Invalid command. usage: TRF <amount> <phone> <pin>." };
      }
      if (pin !== "1234") return { kind: "err", body: "Invalid PIN." };
      const value = parseFloat(amount);
      if (Number.isNaN(value) || value <= 0) return { kind: "err", body: "Invalid amount." };
      if (value > 5000) return { kind: "err", body: "Amount exceeds the per-transaction limit." };
      // Demo: large transfers require OTP confirmation (matches OTP_THRESHOLD=3000).
      if (value >= 3000) {
        return {
          kind: "ok",
          body:
            "Confirmation required for " + value.toFixed(2) +
            ". An OTP was sent; reply CONFIRM <code> (demo code: 123456).",
        };
      }
      return {
        kind: "ok",
        body:
          "Sent " + value.toFixed(2) + " to " + to +
          ". New balance: " + (2500 - value).toFixed(2) + ". Ref: demo-" + Math.random().toString(16).slice(2, 8),
      };
    }

    if (upper.startsWith("CONFIRM ")) {
      const code = text.split(/\s+/)[1];
      if (code === "123456") {
        return { kind: "ok", body: "Sent 2500.00 to +250700000002. New balance: 0.00. Ref: otp-demo" };
      }
      return { kind: "err", body: "Invalid or expired OTP." };
    }

    if (upper.startsWith("JOIN ")) {
      const parts = text.split(/\s+/);
      const pin = parts[parts.length - 1];
      const name = parts.slice(1, -1).join(" ");
      if (!name || !/^\d{4,6}$/.test(pin)) {
        return { kind: "err", body: "Invalid command. usage: JOIN <name> <pin>." };
      }
      return { kind: "ok", body: "Account created for " + name + " (+250700000001). Balance: 0.00." };
    }

    if (upper.startsWith("PIN ")) {
      const parts = text.split(/\s+/);
      if (parts.length !== 3) {
        return { kind: "err", body: "Invalid command. usage: PIN <old> <new>." };
      }
      if (parts[1] !== "1234") return { kind: "err", body: "Invalid PIN." };
      return { kind: "ok", body: "PIN changed successfully." };
    }

    return { kind: "err", body: "Invalid command. Send HELP for usage." };
  }

  function appendLine(text, cls) {
    const div = document.createElement("div");
    div.className = "line " + (cls || "");
    div.textContent = text;
    terminal.appendChild(div);
    terminal.scrollTop = terminal.scrollHeight;
  }

  function runCommand(cmd) {
    if (!cmd.trim()) return;
    appendLine("[+250700000001] > " + cmd, "cmd");
    const r = reply(cmd);
    appendLine(r.body, r.kind);
    // Separator
    const sep = document.createElement("div");
    sep.className = "line muted";
    sep.textContent = "—";
    terminal.appendChild(sep);
    terminal.scrollTop = terminal.scrollHeight;
  }

  if (form && input) {
    form.addEventListener("submit", (e) => {
      e.preventDefault();
      runCommand(input.value);
      input.value = "";
      input.focus();
    });
  }

  document.querySelectorAll(".cmd").forEach((btn) => {
    btn.addEventListener("click", () => {
      const cmd = btn.getAttribute("data-cmd") || "";
      if (input) input.value = cmd;
      runCommand(cmd);
      if (input) input.focus();
    });
  });
})();
