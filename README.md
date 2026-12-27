# betonpixel

## Themes

Every folder in `server/static/themes/` is a theme and shows up in the theme menu automatically:

```
server/static/themes/<id>/
  theme.css     fonts, colors and shapes (CSS variables)
  logo.svg      logo in the footer
  pattern.svg   background pattern
  favicon.ico   browser tab icon
```

To add a theme:

1. Copy an existing folder, e.g. `38c3`, and name it after the new theme (lower case, e.g. `41c3`). The menu shows the name in upper case.
2. Replace `logo.svg`, `pattern.svg` and `favicon.ico`.
3. Change the values in `theme.css`. Keep all variables below the palette, and update the path in `--background-pattern`.
4. Put new fonts into `server/static/css/fonts/` and add them as `@font-face` in `theme.css`.
5. Restart the server.

`server/static/css/style.css` contains only the layout and applies to all themes. The default theme is set by `DEFAULT_THEME` in `server/app.py`.

## Draw patterns

A draw pattern sets the order in which the clients draw the pixels of the image. Every file in `server/patterns/` is a pattern and shows up on the dashboard automatically. Example `server/patterns/diagonal.json`:

```json
{
    "name": "Diagonal",
    "key": "x + y"
}
```

`key` is a formula that gives every pixel a number. Pixels with the smallest number are drawn first, equal numbers are drawn row by row.

- Variables: `x`, `y` (pixel position, starting at 0), `w`, `h` (image size)
- Operators: `+ - * / % ^`, comparisons such as `x < y` (1 if true, 0 if false), `&&`, `||`
- Functions: `min`, `max`, `abs`, `floor`, `ceil`, `round`, `sin`, `cos`, `tan`, `atan2(y, x)`, `hypot(a, b)`, `sqrt`, `rand()` (0 to 1), `pi()`

### Sections

The image can be divided into square sections. The pattern is then applied inside of every section (`x`, `y`, `w`, `h` refer to the section). Select on the dashboard:

- **Off**: the whole image is drawn at once
- **One after another**: every client draws the whole image, section by section
- **Split between clients**: the server distributes the sections to all running clients, every client draws only its own. If a client starts or stops, the sections are distributed again (after a stop this takes up to about 75 seconds).

A pattern can have its own default, which is used if nothing is set on the dashboard:

```json
{
    "name": "Tiles (section by section)",
    "key": "y*w + x",
    "section_mode": "sequence",
    "section_size": 64
}
```

`section_mode` is `off`, `sequence` or `split`.

### Connections

Every client sends over several connections at the same time that share its work. Set the number with `-c`, e.g. `-c 8` (default: 4).

To add a pattern, create the file, check the formula with `cargo test` in `beton-client/` and restart the server. The clients get the formula from the server and do not have to be rebuilt.

## Protocols

The protocol is selected on the dashboard, the clients switch automatically. Every file in `server/protocols/` is a protocol. Example `server/protocols/tcp.json`:

```json
{
    "name": "TCP",
    "transport": "tcp",
    "template": "PX {x} {y} {color}\n"
}
```

`transport` is the way the clients send, `template` is what they send for every pixel:

| Transport | The template is | Notes |
|---|---|---|
| `tcp` | the text for one pixel | many pixels per write |
| `udp` | the text for one pixel | up to 1200 bytes per packet |
| `http` | the URL | one GET request per pixel |
| `ping` | the IPv6 address | one ICMPv6 echo request per pixel, the port is not used |

Placeholders: `{server}` and `{port}` (from the dashboard), `{x}`, `{y}` (decimal), `{xhex}`, `{yhex}` (hexadecimal), `{r}`, `{g}`, `{b}` (two hex digits each), `{color}` (`rrggbb`).

[breakwater](https://github.com/sbernauer/breakwater) and most other pixelflut servers only accept TCP. Do not use UDP, HTTP or ping for them.

There is no standard for HTTP and ping, so adjust the templates in `http.json` and `ping.json` to the pixelflut server. The included ping template is `prefix:X:Y:RRGG:BB00` with decimal X and Y, as used by [Pixelpings](https://pixelpings.ffmuc.net/) at 40C3. Enter only the prefix (the first four blocks) as server, e.g. `2001:678:ed0:1225`. The pixel 960, 540 in `75b54b` is then sent to `2001:678:ed0:1225:960:540:75b5:4b00`.

These fields are optional:

- `rate`: maximum number of pixels per second and client, all connections together. If the server counts per network, divide it by the number of clients there.
- `width`, `height`: size of the canvas, pixels outside are not sent.

They are defaults: values entered on the dashboard take precedence, for every protocol.

A template can also contain the target itself, like `pixelpings.json` does. The server and port on the dashboard are then ignored and can stay set to the normal pixelflut server.

To add a protocol, create the file, check it with `cargo test` in `beton-client/` and restart the server. The clients only have to be rebuilt for a new transport: add a file to `beton-client/src/transport/` and list it in `TRANSPORTS` in `mod.rs`.

Ping needs unprivileged ping sockets (`net.ipv4.ping_group_range`, enabled on most Linux distributions), root or `CAP_NET_RAW`.

## Image size

The dashboard shows the size of the image and can scale it. With only one of the two values, the aspect ratio is kept, with none the original size is used. The setting also applies to images uploaded later. The clients only get the scaled image, the original stays in the `instance` folder on the server.
