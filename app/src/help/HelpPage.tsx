import { useMemo, useState } from "react";
import { Search } from "lucide-react";
import { showGuide, type Chapter } from "../components/Tour";

interface Topic {
  id: string;
  title: string;
  /** Short steps, in the order you'd do them. */
  steps: string[];
  /** Nex's tutorial chapter that shows this on screen. */
  chapter?: Chapter;
}

const TOPICS: Topic[] = [
  {
    id: "start",
    title: "Get started",
    chapter: "Dashboard",
    steps: [
      "Open the Dashboard and press Start all. Your web server, PHP and MySQL start.",
      "Go to Projects and press New project. Pick Laravel, WordPress, React or plain PHP and give it a name.",
      "Press Open on the project. It runs at its own address, like http://shop.test.",
      "Put your own code in the project's folder (⋯ → Open folder) or open it in your editor (⋯ → Open in editor).",
    ],
  },
  {
    id: "services",
    title: "Start, stop and fix services",
    chapter: "Dashboard",
    steps: [
      "Each service on the Dashboard shows whether it runs, its port and its version.",
      "Start or stop one with its own button, or all of them with the button at the top: Start all, which turns into Stop all while anything is running.",
      "If one won't start, its row says why, for example another program using port 80. Logs shows what it wrote.",
      "NexDB can start them when Windows starts: Settings → General.",
    ],
  },
  {
    id: "projects",
    title: "Projects",
    chapter: "Projects",
    steps: [
      "Every folder in your projects folder is a project with its own address.",
      "New project makes a ready-to-run app. Clone downloads one from GitHub and sets it up. Import copies projects from Laragon, XAMPP or WAMP.",
      "Open a project's page for its folder, PHP version, database, Git branch, and Laravel buttons.",
      "Each project can use its own PHP version: project page → PHP.",
    ],
  },
  {
    id: "databases",
    title: "Databases",
    chapter: "Database",
    steps: [
      "On the Database page, pick MySQL or PostgreSQL at the top.",
      "New database makes one. NexDB then offers to connect it to a project; you can skip that.",
      "Connecting writes the project's .env (Laravel) or wp-config.php (WordPress) and keeps the old file as a .backup. Other apps get the values to copy.",
      "Pick a database to browse tables, edit rows, run SQL (ready-made commands help), back it up or restore it.",
      "Users makes database users with their own passwords. phpMyAdmin is there too if you prefer it.",
    ],
  },
  {
    id: "share",
    title: "Share a project",
    steps: [
      "Open a project and go to its Share tab.",
      "On the same Wi-Fi: turn sharing on and scan the QR code with your phone.",
      "Anywhere (4-year plan): Public link makes a temporary https address that works until you stop it.",
      "A whole app with a separate front end and Laravel API can share as one link.",
    ],
  },
  {
    id: "nexhost-ssh",
    title: "Connect to a site with SSH",
    chapter: "New in 0.5.5",
    steps: [
      "NexHost → your site → SSH: turn SSH on and add a login per person. Copy the password; it's shown once.",
      "In Cloudflare, add a public hostname of type SSH, like ssh.yourdomain.com, pointing at ssh://localhost:2222.",
      "On the other PC: install cloudflared (Windows: winget install --id Cloudflare.cloudflared), then run the command NexHost shows and type the password.",
      "Files with WinSCP or FileZilla: run cloudflared access tcp --hostname ssh.yourdomain.com --url localhost:2222, then connect with SFTP to localhost port 2222.",
      "Logins can use files and site commands (php artisan, composer, git, npm). Full shell is for people you trust with this whole PC.",
    ],
  },
  {
    id: "nexhost",
    title: "Host a test site with NexHost",
    chapter: "New in 0.5.5",
    steps: [
      "NexHost comes with plans that include it, like the 4-year plan. Open NexHost in the sidebar and press New site.",
      "Drag your website's files, folders or a .zip from Explorer onto NexDB. A zip can be unpacked in place.",
      "Database → Create database gives the site its own database and user. Laravel sites can get them written into .env.",
      "Settings → Sharing → NexHost connection: with your own domain, use your Cloudflare tunnel token and type the domain; without one, use ngrok's authtoken and free address.",
      "With Cloudflare, add a public hostname per site (or *.yourdomain.com) pointing at http://localhost:8899 in the Cloudflare dashboard.",
      "Go live gives the site a fixed https address. It works only while this PC is on and NexDB is open.",
    ],
  },
  {
    id: "nexprobe",
    title: "Test APIs with NexProbe",
    chapter: "New in 0.6.5",
    steps: [
      "Click NexProbe in the sidebar, or Test its API in a project's ⋯ menu. It opens in its own window.",
      "Pick a method, type the address and press Send. Cancel stops a slow request.",
      "Routes lists a Laravel project's routes. Click one to fill in the request, then replace the highlighted parts with real values.",
      "Environments fill in variables like {{base_url}}. Saved keeps requests you use often, and History keeps what you sent.",
      "Auth adds a Bearer token or Basic sign-in. It's kept encrypted on this computer.",
    ],
  },
  {
    id: "terminal",
    title: "Terminal",
    chapter: "Terminal",
    steps: [
      "The Terminal page is PowerShell with NexDB's PHP, Composer, Node and Git ready.",
      "Ctrl+Shift+T opens a new tab, Ctrl+Shift+W closes it, Ctrl+Tab switches. Double-click a tab to rename it.",
      "Open in new window gives you a terminal you can move and resize.",
      "Select text and press Ctrl+C to copy; Ctrl+V pastes.",
    ],
  },
  {
    id: "versions",
    title: "Versions and extras",
    chapter: "Versions",
    steps: [
      "Versions installs other PHP, Node and MySQL versions and sets the default.",
      "Extras like Redis, Mailpit and PostgreSQL install from the same page.",
      "PHP settings: extensions, limits like upload size, and your own php.ini lines per version.",
    ],
  },
  {
    id: "trouble",
    title: "When something goes wrong",
    chapter: "Check my setup",
    steps: [
      "Open Check my setup. NexDB checks ports, services, sites and projects, and offers a fix for each problem.",
      "A site shows the wrong project or doesn't open: Set up addresses on the Projects page adds its .test address.",
      "Still stuck? Save support report on Check my setup makes a zip you can send for help. It leaves out passwords.",
    ],
  },
  {
    id: "backup",
    title: "Backups and moving",
    steps: [
      "Settings → Backups saves your databases on a schedule.",
      "A database's Backups tab makes a backup now, or restores one.",
      "Moved the NexDB folder or reinstalled Windows? Install NexDB and setup offers to use your old folder, so everything is back.",
      "Uninstalling asks whether to keep the NexDB folder. Keeping it is the default.",
    ],
  },
  {
    id: "keys",
    title: "Keyboard shortcuts",
    chapter: "Search",
    steps: [
      "Ctrl+K: search pages, projects, databases and actions.",
      "Ctrl+1 to Ctrl+9 and Ctrl+0: open the sidebar's pages, top to bottom.",
      "Ctrl+` (the key left of 1): open a new terminal, from any page. On the Terminal page, Ctrl+Shift+T and Ctrl+Shift+W open and close tabs.",
      "Tab moves between controls; the first Tab press offers Skip to page content.",
      "Esc closes menus, panels and the tutorial.",
    ],
  },
];

/** A short user guide: plain steps per topic, with a Show me button for Nex's tutorial. */
export function HelpPage() {
  const [query, setQuery] = useState("");
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return TOPICS;
    return TOPICS.filter((t) => t.title.toLowerCase().includes(q) || t.steps.some((s) => s.toLowerCase().includes(q)));
  }, [query]);

  return (
    <main className="panel help">
      <header className="panel-head dash-head">
        <div>
          <h1>Help</h1>
          <p className="dash-summary">How to do things in NexDB, step by step.</p>
        </div>
        <div className="dash-actions">
          <button className="btn btn-primary" onClick={() => showGuide()}>
            Start the tutorial
          </button>
        </div>
      </header>

      <div className="panel-body dash-body">
        <label className="help-search">
          <Search size={14} aria-hidden="true" />
          <span className="visually-hidden">Search help</span>
          <input
            className="input"
            type="search"
            placeholder="Search help, for example .env or port 80"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>

        <nav className="help-jump" aria-label="Topics">
          {shown.map((t) => (
            <a key={t.id} href={`#help-${t.id}`} className="btn btn-small btn-quiet">
              {t.title}
            </a>
          ))}
        </nav>

        {shown.length === 0 && (
          <p className="lede" role="status">
            Nothing matches “{query}”. Try another word, or press Ctrl+K to search projects and databases.
          </p>
        )}

        <div className="help-topics">
          {shown.map((t) => (
            <section key={t.id} id={`help-${t.id}`} className="help-topic" aria-labelledby={`help-${t.id}-title`}>
              <div className="help-topic-head">
                <h2 id={`help-${t.id}-title`}>{t.title}</h2>
                {t.chapter && (
                  <button className="btn btn-small" onClick={() => showGuide(t.chapter)}>
                    Show me
                  </button>
                )}
              </div>
              <ol>
                {t.steps.map((s) => (
                  <li key={s}>{s}</li>
                ))}
              </ol>
            </section>
          ))}
        </div>
      </div>
    </main>
  );
}
