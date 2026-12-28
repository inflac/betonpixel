import os
import logging

from flask import Flask, render_template, request, redirect, url_for, session, send_from_directory, jsonify, flash
from flask_socketio import SocketIO, emit, disconnect
from authlib.integrations.flask_client import OAuth, OAuthError
from authlib.integrations.base_client import MismatchingStateError
from flask_wtf.csrf import CSRFProtect
from flask_wtf.csrf import CSRFError
from functools import wraps
from urllib.parse import urlparse

from dotenv import load_dotenv
from datetime import datetime


from models import db, Config, Clients, ActiveClients, Users
from filehandler import sanitize_file, safe_file
from utils import sanitize_string, generate_random, hash_token, is_valid_ip, is_valid_discord_id, positive_int
from patterns import PATTERNS, SECTION_MODES, DEFAULT_SECTION_SIZE, valid_pattern, valid_section_mode
from protocols import PROTOCOLS, valid_protocol, protocol_problem
from images import MAX_SIDE, original_path, render, image_info

load_dotenv()

logger = logging.getLogger()


app = Flask(__name__)
csrf = CSRFProtect(app)

app.config['SQLALCHEMY_DATABASE_URI'] = 'sqlite:///config.db'
app.config['SQLALCHEMY_TRACK_MODIFICATIONS'] = True

# initialize the app with Flask-SQLAlchemy
db.init_app(app)
# Create the database tables
with app.app_context():
    db.create_all()
    # Initilize the Config object
    config = Config.get_instance()

# Configure flask app with parameters from .env file
app.secret_key = os.environ.get('FLASK_SECRET_KEY')
app.config['UPLOAD_FOLDER'] = os.environ.get('UPLOAD_FOLDER')
app.config['MAX_CONTENT_LENGTH'] = 5 * 1024 * 1024  # 5MB limit

# CSRF tokens stay valid as long as the session. The default of one hour breaks pages that stay open longer.
app.config['WTF_CSRF_TIME_LIMIT'] = None

# Cookie flags
app.config['SESSION_COOKIE_SECURE'] = True
app.config['SESSION_COOKIE_HTTPONLY'] = True
app.config['SESSION_COOKIE_SAMESITE'] = 'lax'

# Without cors_allowed_origins only pages from this server can connect, whatever its address is
socketio = SocketIO(app)


# Every folder static/themes/<id>/ with a theme.css is a theme, the display name is the id in upper case
THEMES_FOLDER = os.path.join(app.static_folder, "themes")
THEMES = {theme: theme.upper() for theme in sorted(os.listdir(THEMES_FOLDER))
          if os.path.isfile(os.path.join(THEMES_FOLDER, theme, "theme.css"))}
DEFAULT_THEME = "38c3"


oauth = OAuth(app)
discord = oauth.register(
    name='discord',
    client_id=os.environ.get('DISCORD_CLIENT_ID'),
    client_secret=os.environ.get('DISCORD_CLIENT_SECRET'),
    authorize_url='https://discord.com/oauth2/authorize',
    access_token_url='https://discord.com/api/oauth2/token',
    api_base_url='https://discord.com/api/',
    client_kwargs={'scope': 'identify'},
)

@app.before_request
def redirect_to_https():
    """Browsers don't keep the login on http://, except on this computer. The clients still use http://."""
    port = os.environ.get('HTTPS_PORT')
    host = urlparse(request.host_url).hostname
    if (port and not request.is_secure and host not in ('127.0.0.1', 'localhost')
            and request.method == 'GET' and 'text/html' in request.headers.get('Accept', '')):
        return redirect(f"https://{host}:{port}{request.full_path.rstrip('?')}")


def login_required(view):
    """
    Decorator function to protect routes that require authentication.
    Redirects unauthenticated users to the login page.
    """
    @wraps(view)
    def decorated_view(*args, **kwargs):
        # Redirect to the login route if the user do not have a session
        if not session.get('login'):
            return redirect(url_for('login', next=request.url))

        # If the session doesn't belong to a user anymore, return index page
        if not Users.find(**session['login']):
            session.clear()
            return redirect(url_for('index'))

        return view(*args, **kwargs)
    return decorated_view

def start_session(user, name: str, **login):
    """Log the user in. login is what the user is recognized by: discord_id or token_hash."""
    session['login'] = login
    session['admin'] = user.admin
    user.set_login(name)
    return redirect(url_for('dashboard'))

@app.route('/login', methods=['GET', 'POST'])
def login():
    problem = None
    if request.method == 'POST':
        token_hash = hash_token(request.form.get('token', '').strip())
        user = Users.find(token_hash=token_hash)
        if user:
            return start_session(user, user.name, token_hash=token_hash)
        logger.warning(f"Login with a wrong token from {request.remote_addr}")
        problem = "This token is not valid."
    return render_template('login.html', problem=problem,
                           discord=discord.client_id and discord.client_secret), 403 if problem else 200

@app.route('/login/discord')
def login_discord():
    redirect_uri = url_for('auth', _external=True)
    return discord.authorize_redirect(redirect_uri)

@app.route('/auth')
def auth():
    try:
        token = discord.authorize_access_token()
    except OAuthError as e:                             # E.g. the user clicked on cancel
        cookie = "with" if app.config['SESSION_COOKIE_NAME'] in request.cookies else "without"
        logger.warning(f"Login failed on {request.host_url} {cookie} cookie: {e}")
        if isinstance(e, MismatchingStateError):        # Started in another browser or on another address
            return error_page("Login failed. Please start again and stay in the same browser.")
        return error_page("Login failed")

    response = discord.get('users/@me', token=token)
    if not response.ok:
        return error_page("Failed to fetch user data from Discord")

    # Users are recognized by their id, because names can be changed and then be taken by someone else
    user_data = response.json()
    discord_id = user_data['id']

    user = Users.find(discord_id=discord_id)
    if not user and discord_id == os.getenv("ADMIN_DISCORD_ID"): # Preconfigured admin
        if not Users.add_user(discord_id=discord_id, admin=True):
            return error_page("User couldn't be added to the database")
        user = Users.find(discord_id=discord_id)
    if not user:
        return error_page(f"You are not registered yet. Send your Discord ID to an admin. {discord_id}"), 403

    return start_session(user, user_data['username'], discord_id=discord_id)


@app.route('/logout', methods=['GET'])
def logout():
    if session.get('login'):
        session.clear()
        return render_template("index.html", message="You have been logged out successfully!")
    else:
        return error_page("You are already logged out")

@app.route('/', methods=['GET'])
def index():
    return render_template("index.html", clients=Clients.get_all_clients())

@app.route('/dashboard', methods=['GET'])
@login_required
def dashboard():
    uploads_content = os.listdir(os.path.join("static", "uploads"))
    if len(uploads_content) > 1:
        logger.error("handle this case where uploadsfolder contains multiple images")
        error_page("An error occurred on the server side.")
    elif len(uploads_content) == 1:
        config = Config.get_instance()
        return render_template('dashboard.html', image=uploads_content[0], config=config,
                               patterns=PATTERNS, pattern=valid_pattern(config.draw_mode),
                               section_modes=SECTION_MODES, default_section_size=DEFAULT_SECTION_SIZE,
                               protocols=PROTOCOLS, protocol=valid_protocol(config.protocol),
                               image_info=current_image_info(), max_side=MAX_SIDE,
                               problem=protocol_problem(config.protocol, config.server, config.ipv6_only))
    return render_template('index.html', config=Config.get_instance())

@app.route('/clients', methods=['GET', 'POST'])
@login_required
def clients():
    if request.method == "GET":
        return render_template("clients.html", clients=Clients.get_all_clients())
    if request.method == "POST":
        ip = sanitize_string(request.form.get("ip"))
        if is_valid_ip(ip):
            Clients.add_client(ip, generate_random())
            return redirect(url_for("clients"))
        return error_page("The entered string does not match the format of IPv4 or IPv6")

@app.route("/kick_client", methods=["POST"])
@login_required
def kick_client():
    ip = sanitize_string(request.args.get("ip"))
    Clients.remove_client(ip)
    return redirect(url_for("clients"))

@app.route('/users', methods=['GET', 'POST'])
@login_required
def users():
    if not session.get("admin"): return error_page("Permission denied! This action has been logged.")
    if request.method == "GET":
        return render_template("users.html", users=Users.get_all_users())
    if request.method == "POST":
        admin = request.form.get("admin") == "on"
        if "name" in request.form:                          # User with a login token
            name = sanitize_string(request.form["name"], extend_allowd_chars=True).strip()[:50]
            if not name:
                return error_page("The name is empty or has invalid characters")
            token = generate_random(24)
            if not Users.add_user(token_hash=hash_token(token), name=name, admin=admin):
                return error_page("There is already a user with this name")
            # Only the hash is saved, so this is the only time the token can be shown
            return render_template("users.html", users=Users.get_all_users(), new_name=name, new_token=token)

        discord_id = request.form.get("discord_id", "").strip()
        if not is_valid_discord_id(discord_id):
            return error_page("This is not a Discord ID. It has 17 to 20 digits.")
        Users.add_user(discord_id=discord_id, admin=admin)
        return redirect(url_for("users"))

@app.route('/kick_user', methods=['POST'])
@login_required
def kick_user():
    if not session.get("admin"): return error_page("Permission denied! This action has been logged.")
    Users.remove_user(positive_int(request.args.get("id")))
    return redirect(url_for("users"))
    

def current_image_info() -> dict:
    return {'url': '/' + Config.get_instance().image_path,
            **image_info(app.instance_path, app.config['UPLOAD_FOLDER'])}

def update_image(width, height) -> bool:
    """Scale the uploaded image and tell everyone about it. Returns False if that is not possible."""
    path = render(app.instance_path, app.config['UPLOAD_FOLDER'], width, height)
    if path is None:
        return False
    Config.set_image_path(path)
    Config.set_last_update(datetime.now())
    socketio.emit('image_update', {'image_url': path, **current_image_info()})
    return True

@app.route("/upload", methods=['POST'])
@login_required
def upload():
    if not request.files.get('file'):
        return redirect(url_for('dashboard'))
    
    file = sanitize_file(request.files.get('file'), app.config['MAX_CONTENT_LENGTH'])
    if file != False:
        _, file_extension = os.path.splitext(file.filename)
        if safe_file(file, original_path(app.instance_path, file_extension.lower())):
            config = Config.get_instance()
            if not update_image(config.image_width, config.image_height):
                return error_page("An error occured while scaling the image")

            return redirect(url_for('dashboard'))
        else:
            return error_page("An error occured while saving the file")
    else:
        return error_page("An error occured while sanitizing the uploaded file")

@app.route("/update_config", methods=['POST'])
@login_required
def update_config():
    try:
        data = request.get_json()
        if not data: return redirect(url_for("dashboard"))
        
        # Sanitize form input (event the reflection is already sanitized by default)
        server = sanitize_string(data.get('server', ''), allow_colon=True) # IPv6 addresses contain colons
        port = sanitize_string(str(data.get('port') or 0))
        offset_x = sanitize_string(str(data.get('offsetX') or 0))
        offset_y = sanitize_string(str(data.get('offsetY') or 0))
        pattern = valid_pattern(data.get('pattern'))
        protocol = valid_protocol(data.get('protocol'))
        optional = {
            'client_limit': positive_int(data.get('clientLimit')),
            'canvas_width': positive_int(data.get('canvasWidth')),
            'canvas_height': positive_int(data.get('canvasHeight')),
            'section_mode': valid_section_mode(data.get('sectionMode')),
            'section_size': positive_int(data.get('sectionSize')),
            'ipv6_only': data.get('ipv6Only') == '1',
        }
        image_size = [min(size, MAX_SIDE) if size else None
                      for size in (positive_int(data.get('imageWidth')), positive_int(data.get('imageHeight')))]

        Config.set_server(server)
        Config.set_port(port)
        Config.set_offset_x(offset_x)
        Config.set_offset_y(offset_y)
        Config.set_draw_mode(pattern)
        Config.set_protocol(protocol)
        Config.set_optional(**optional)
        Config.set_last_update(datetime.now())

        config = Config.get_instance()
        if image_size != [config.image_width, config.image_height] and update_image(*image_size):
            Config.set_optional(image_width=image_size[0], image_height=image_size[1])

        # Emit the updated config to all connected clients
        socketio.emit('config_update', {
            'server': data.get('server', ''),
            'port': data.get('port', ''),
            'offset_x': data.get('offsetX', 0),
            'offset_y': data.get('offsetY', 0),
            'pattern': pattern,
            'protocol': protocol,
            **optional,
            'image_width': config.image_width,
            'image_height': config.image_height,
            'problem': protocol_problem(protocol, server, optional['ipv6_only'])
        })
        return jsonify({**current_image_info(), 'problem': protocol_problem(protocol, server, optional['ipv6_only'])})

    except Exception as e:
        logger.error(e)
        return error_page("An error occured while trying to update the config")


@app.route("/get_config", methods=["GET"])
def get_config():
    secret = request.headers.get("X-API-Token")
    if not secret: return redirect(url_for("index"))

    ip = request.headers.get('X-Forwarded-For', request.remote_addr)
    client = Clients.get_client_by_ip(ip)
    if client and ip == client.ip and client.secret == secret:
        config = Config.to_dict()
        config["draw_mode"] = valid_pattern(config["draw_mode"])
        config["draw_key"] = PATTERNS[config["draw_mode"]]["key"]
        config["protocol"] = valid_protocol(config["protocol"])
        protocol = PROTOCOLS[config["protocol"]]
        config["transport"] = protocol["transport"]
        config["template"] = protocol["template"]
        config["start"] = protocol["start"]
        # Values from the dashboard take precedence over those of the protocol
        config["rate"] = config.pop("client_limit") or protocol["rate"]
        config["width"] = config.pop("canvas_width") or protocol["width"]
        config["height"] = config.pop("canvas_height") or protocol["height"]

        # Same for the sections and the pattern
        pattern = PATTERNS[config["draw_mode"]]
        mode = config.pop("section_mode") or pattern["section_mode"] or "off"
        size = config["section_size"] or pattern["section_size"] or DEFAULT_SECTION_SIZE
        config["section_size"] = size if mode != "off" else None
        instance = sanitize_string(request.headers.get("X-Client-Instance", ""))[:64]
        part, parts = ActiveClients.check_in(ip, instance)
        config["part"], config["parts"] = (part, parts) if mode == "split" else (0, 1)
        return jsonify(config)
    return redirect(url_for("index"))

def current_theme() -> str:
    theme = request.cookies.get("theme")
    return theme if theme in THEMES else DEFAULT_THEME

@app.context_processor
def inject_theme():
    return {"theme": current_theme(), "themes": THEMES}

@app.route("/set_theme", methods=["POST"])
def set_theme():
    theme = request.form.get("theme")
    if theme not in THEMES:
        return error_page("Invalid theme selected.")

    # Only return to pages that can be reopened with GET (not e.g. /logout or /set_theme)
    pages = [url_for(page) for page in ("index", "login", "dashboard", "clients", "users")]
    previous = urlparse(request.referrer or "").path
    resp = redirect(previous if previous in pages else url_for("index"))
    resp.set_cookie("theme", theme, max_age=60*60*24*365,
                    secure=True, httponly=True, samesite="Lax")
    return resp


@app.route('/favicon.ico', methods=['GET'])
def favicon():
    return send_from_directory(os.path.join(THEMES_FOLDER, current_theme()), 'favicon.ico', mimetype='image/vnd.microsoft.icon')

def error_page(error_message: str):
    error_message = sanitize_string(error_message, extend_allowd_chars=True)
    return render_template('index.html', message=error_message)


@app.errorhandler(CSRFError)
def handle_csrf_error(error):
    # E.g. a page from before the last login or logout. The page shown here has a new token.
    logger.warning(f"{request.path} rejected: {error.description}")
    return error_page("This page was outdated. Please try again."), 400


# WebSocket event for testing connection
@socketio.on('connect')
def handle_connect():
    logger.debug(f"Client connected | IP: {request.remote_addr}")

@socketio.on('disconnect')
def handle_disconnect():
        logger.debug(f"Client disconnected | IP: {request.remote_addr}")

if __name__ == '__main__':
    # The browser debugger would print a traceback every time a websocket is closed.
    # Real errors still show up in the terminal.
    socketio.run(app, debug=True, use_debugger=False, host="127.0.0.1", port=5000)
