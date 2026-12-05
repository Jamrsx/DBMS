# Testing NexDB on Ubuntu 26.04 (VMware)

The VM needs internet (NAT network). Nothing besides NexDB needs installing, except `libfuse2t64`
for the AppImage test at the end.

## Before you start

1. GitHub → Jamrsx/DBMS → Actions → newest green **NexDB Linux app** run → Artifacts →
   download `nexdb-linux` (a .zip holding the `.deb` and the `.AppImage`).
2. Copy the .zip into the VM (drag and drop with VMware Tools, or download it inside the VM) and
   unzip it in `~/Downloads`.

## In the VM

Open Terminal with Ctrl+Alt+T for the commands.

| # | Do this | Expected |
|---|---|---|
| 1 | `cd ~/Downloads && sudo apt install ./NexDB_*_amd64.deb` | apt installs NexDB and any missing parts, no errors |
| 2 | Open NexDB from the app grid (Super key → type NexDB) | Window and Nex appear, no blank screen |
| 3 | Setup wizard, first page | Install folder shows `/home/<you>/NexDB`; no "must be a full path" error |
| 4 | System check step | Ports 80, 443, 3306 listed as free or with the program using them; no Visual C++ line |
| 5 | Port card: press **Let NexDB use port 80**, then **Cancel** in the password window | Card says NexDB will use port 8080 and offers **Try port 80 again** |
| 6 | Press **Try port 80 again**, type your password | Card says port 80 is open |
| 7 | Pick versions | Apache, nginx, PHP 8.2–8.6, MySQL, PostgreSQL, Redis, Node offered; MariaDB and Memcached say no Linux download yet |
| 8 | Finish setup (Apache + PHP + MySQL) | Downloads and unpacks without errors |
| 9 | Start all, open `http://localhost` in Firefox | Page loads; PHP info shows |
| 10 | Create a project `myshop`, open `http://myshop.test` | Password asked once, then the site opens |
| 11 | phpMyAdmin: create a database | Works |
| 12 | NexDB terminal: `php -v`, `composer -V`, `node -v` | Each prints a version |
| 13 | New normal Terminal window (Ctrl+Alt+T): `php -v` | Prints NexDB's PHP version (log out and in once if it says not found) |
| 14 | Start Mailpit, send a test mail from NexDB | Mail shows in Mailpit |
| 15 | Turn on HTTPS for `myshop`, open `https://myshop.test` in Firefox, then in Chrome if installed | Password asked once for the certificate; padlock, no warning |
| 16 | Close the NexDB window | NexDB keeps running: tray icon at top right (Ubuntu), or the window minimises |
| 17 | Settings → **Open at login** on, then off | `~/.config/autostart/nexdb.desktop` appears, then goes |
| 18 | Delete a project, then restore it from NexDB's Trash list | Project goes to the Trash in Files, then comes back |
| 19 | Quit NexDB from the tray menu, then `ss -ltnp` | No httpd, mysqld or php-fpm left listening |
| 20 | `sudo apt install libfuse2t64`, then `chmod +x NexDB_*.AppImage && ./NexDB_*.AppImage` | Same NexDB window opens from the AppImage |

Write down anything that looks wrong, with a screenshot (Print Screen key).

## Clean up

1. `sudo apt remove nex-db`
2. `rm -rf ~/NexDB ~/.local/share/com.jamrsx.nexdb ~/.local/share/DevManager ~/.config/com.jamrsx.nexdb`
3. If port 80 was opened: `sudo rm /etc/sysctl.d/60-nexdb-ports.conf`
4. If project addresses were added: `sudo nano /etc/hosts`, delete the lines from `# NexDB begin`
   to `# NexDB end`.
5. If HTTPS was turned on: `sudo rm /usr/local/share/ca-certificates/nexdb-local-ca.crt && sudo update-ca-certificates --fresh`
