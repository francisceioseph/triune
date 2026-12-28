# Tutorial 6: Two people, one machine

**Status:** Draft

This chapter gives `root` a password, makes a second user, and shows what one user cannot do to the other. It takes about twenty minutes:

```bash
cargo run --release -p tos -- run shared
```

`shared` is a folder where the disk stays, so that the users are there the next time.

## 1. Take the machine

The session begins as `me`, without a question. Ask for more:

```sh
su
```

```
root has no password yet. Who chooses it now owns this machine.
New password:
```

Type one, twice. The terminal shows nothing while you do. You are `root` now, and every later `su` asks for this password. Look at what is kept of it:

```sh
cat /etc/shadow
```

After `$5$rounds=1000$` and a salt there is what SHA-256 makes of your password, a thousand times over. It cannot be turned back. One can only guess, and each guess costs as much as you just waited. The salt is there so that two people with the same password do not have the same line.

## 2. A second user

Still as `root`:

```sh
useradd -c 'Ana' ana
passwd ana
groupadd lab
usermod -a -G lab ana
usermod -a -G lab me
exit
```

`useradd` wrote a line in each of three files and made `/home/ana`. Until `passwd` ran, the password of `ana` was `!`, which nothing matches.

The window Users, in the folder `/apps`, does the same with the mouse. It has no rights of its own: it asks for the password of `root`, gives it to `su`, and runs these commands.

## 3. What one cannot do to the other

As `me`, try to look:

```sh
ls /home/ana
cat /etc/shadow
```

Both give `Permission denied`. Then become `ana`, with the password that you gave this user, and leave something:

```sh
su ana
echo 'for me only' > ~/secret
id
exit
```

`id` shows two groups, `ana` and `lab`. A folder for both users needs `root` once more:

```sh
su -c 'mkdir /home/lab && chown :lab /home/lab && chmod 2770 /home/lab'
```

The mode has four digits: the owner and the group may do everything (`7` and `7`), others nothing (`0`), and the `2` gives what is made in the folder to the group `lab`. You are not in it yet: a session gets its groups when it begins. Leave with `exit`, start the machine again, and `echo hello > /home/lab/note` works for you as for `ana`. Ana can read the note, and nobody else.

## 4. A machine that asks

Now have the machine ask who is there. Open the table of the first process as `root`:

```sh
su -c 'edit /etc/inittab'
```

Change the last line to this one, and save:

```
console::respawn:/bin/login -w
```

Leave with `exit`, and start the machine with a window:

```bash
cargo run --release -p tos -- run --display --shell shared
```

`--shell` matters here. Without it, `tos run --display` types the command that opens the workspace, and those keys would go to the field for the name. A login screen asks for a name and a password. Log out, and it is back for the next person. Its button stops the machine.

## 5. What happens behind the window

Three programs take part, and only the smallest has power:

| Program | Runs as | Knows |
|---------|---------|-------|
| `login` | `root` | the file with the passwords |
| `windows` | `welcome` | the screen and the keys |
| `welcome` | `welcome` | what was typed |

`welcome` cannot open `/etc/shadow`. If someone found a mistake in the thousands of lines that draw a window, they would be a user who owns nothing.

Before it asks, `login` calls `vhangup`. Someone may leave a program behind that waits for keys, and log out. Without that call it would hear the next password that somebody types. With it, whatever the program has open of the console, the screen and the mouse gives an error from then on. [ADR-0125](../adr/0125-users-who-share-a-machine.md) has the rest of the design.

## What to try

- Remove `ana` while a program of `ana` runs, and after it ended. What stays on the disk, and to whom does `ls -l` say that it belongs?
- `ps -A -o user,comm` shows who runs what. Which programs run as `root`, and could they do with less?
- Whoever has the file of the disk can read all of it, on the host. What would it take to change that?
