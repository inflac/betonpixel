import os
import logging

from flask import Flask, render_template, request, redirect, url_for, session, send_from_directory, jsonify, send_file, flash
from flask_socketio import SocketIO, emit, disconnect
from authlib.integrations.flask_client import OAuth
from flask_wtf.csrf import CSRFProtect
from functools import wraps
from urllib.parse import urlparse

from dotenv import load_dotenv
from datetime import datetime


from models import db, add_missing_columns, Config, Clients, Users
from filehandler import sanitize_file, safe_file
from utils import sanitize_string, generate_random, is_valid_ip, positive_int
from patterns import PATTERNS, valid_pattern
from protocols import PROTOCOLS, valid_protocol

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
    add_missing_columns()
    # Initilize the Config object
    config = Config.get_instance()

# Configure flask app with parameters from .env file
app.secret_key = os.environ.get('FLASK_SECRET_KEY')
app.config['UPLOAD_FOLDER'] = os.environ.get('UPLOAD_FOLDER')
app.config['MAX_CONTENT_LENGTH'] = 5 * 1024 * 1024  # 5MB limit

# Cookie flags
app.config['SESSION_COOKIE_SECURE'] = True
app.config['SESSION_COOKIE_HTTPONLY'] = True
app.config['SESSION_COOKIE_SAMESITE'] = 'lax'

socketio = SocketIO(app, cors_allowed_origins=["http://127.0.0.1:5000"])


# Every folder static/themes/<id>/ with a theme.css is a theme, the display name is the id in upper case
THEMES_FOLDER = os.path.join(app.static_folder, "themes")
THEMES = {theme: theme.upper() for theme in sorted(os.listdir(THEMES_FOLDER))
          if os.path.isfile(os.path.join(THEMES_FOLDER, theme, "theme.css"))}
DEFAULT_THEME = "38c3"


oauth = OAuth(app)
github = oauth.register(
    name='github',
    client_id=os.environ.get('GITHUB_CLIENT_ID'),
    client_secret=os.environ.get('GITHUB_CLIENT_SECRET'),
    authorize_url='https://github.com/login/oauth/authorize',
    access_token_url='https://github.com/login/oauth/access_token',
    client_kwargs={'scope': 'user:name'},
)

def login_required(view):
    """
    Decorator function to protect routes that require authentication.
    Redirects unauthenticated users to the login page.
    """
    @wraps(view)
    def decorated_view(*args, **kwargs):
        # Redirect to the login route if the user do not have a session
        if not session.get('token'):
            return redirect(url_for('login', next=request.url))

        # If username from session don't dissolve to a user obj, return index page
        user = Users.get_user_from_users(session['user_name'])
        if not user:
            session.clear()
            return redirect(url_for('index'))

        return view(*args, **kwargs)
    return decorated_view

@app.route('/login')
def login():
    redirect_uri = url_for('auth', _external=True)
    return github.authorize_redirect(redirect_uri)

@app.route('/auth')
def auth():
    token = github.authorize_access_token()
    if not token: 
        return error_page("Login failed")

    user = github.get('https://api.github.com/user', token=token)
    if not user.ok:
        return error_page("Failed to fetch user data from GitHub")

    user_data = user.json()
    session['user_name'] = user_data['login']

    user = Users.get_user_from_users(session['user_name'])

    if user:                                            # Authenticate existing user
        session['token'] = token
        if user.admin: session['admin'] = True
        user.set_last_login_date()
        return redirect(url_for('dashboard'))
    else:                                               # User not registered yet
        # Check if user is the preconfigured admin
        if user_data['login'] == os.getenv("ADMIN_GITHUB_USERNAME"):
            if Users.add_user_to_users(session['user_name'], admin=True):
                session['admin'] = True
                user = Users.get_user_from_users(user_data['login'])
                user.set_last_login_date()
                return redirect(url_for('dashboard'))
            return error_page("User couldn't be added to the database")
    return redirect(url_for("index"))


@app.route('/logout', methods=['GET'])
def logout():
    if session.get('token'):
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
                               protocols=PROTOCOLS, protocol=valid_protocol(config.protocol))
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
        username = sanitize_string(request.form.get("username", ""))
        admin = sanitize_string(request.form.get("admin", ""))
        if admin != "on": admin = False 
        else: admin = True
        Users.add_user_to_users(username, admin)
        return redirect(url_for("users"))

@app.route('/kick_user', methods=['POST'])
@login_required
def kick_user():
    if not session.get("admin"): return error_page("Permission denied! This action has been logged.")
    username = sanitize_string(request.args.get("username", ""))
    Users.remove_user(username)
    return redirect(url_for("users"))
    

@app.route("/upload", methods=['POST'])
@login_required
def upload():
    if not request.files.get('file'):
        return redirect(url_for('dashboard'))
    
    file = sanitize_file(request.files.get('file'), app.config['MAX_CONTENT_LENGTH'])
    if file != False:
        # Remove old image
        uploads_content = os.listdir(app.config['UPLOAD_FOLDER'])
        if len(uploads_content) == 1:
            os.remove(os.path.join(app.config['UPLOAD_FOLDER'], uploads_content[0]))
        # Prepare file path for new image
        _, file_extension = os.path.splitext(file.filename)
        file_path = os.path.join(app.config['UPLOAD_FOLDER'], "pixelimg" + file_extension)
        # Save new image
        if safe_file(file, file_path):
            Config.set_image_path(file_path)
            Config.set_last_update(datetime.now())

            # Notify all connected clients about the new image
            socketio.emit('image_update', {'image_url': file_path})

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
        client_limit = positive_int(data.get('clientLimit'))
        canvas_width = positive_int(data.get('canvasWidth'))
        canvas_height = positive_int(data.get('canvasHeight'))

        Config.set_server(server)
        Config.set_port(port)
        Config.set_offset_x(offset_x)
        Config.set_offset_y(offset_y)
        Config.set_draw_mode(pattern)
        Config.set_protocol(protocol)
        Config.set_limits(client_limit, canvas_width, canvas_height)
        Config.set_last_update(datetime.now())

        # Emit the updated config to all connected clients
        socketio.emit('config_update', {
            'server': data.get('server', ''),
            'port': data.get('port', ''),
            'offset_x': data.get('offsetX', 0),
            'offset_y': data.get('offsetY', 0),
            'pattern': pattern,
            'protocol': protocol,
            'client_limit': client_limit,
            'canvas_width': canvas_width,
            'canvas_height': canvas_height
        })
        return redirect(url_for("dashboard"))

    except Exception as e:
        logger.error(e)
        return error_page("An error occured while trying to update the config")


@app.route("/get_config", methods=["GET"])
def get_config():
    secret = request.headers.get("X-API-Token")
    print(secret)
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
        # Values from the dashboard take precedence over those of the protocol
        config["rate"] = config.pop("client_limit") or protocol["rate"]
        config["width"] = config.pop("canvas_width") or protocol["width"]
        config["height"] = config.pop("canvas_height") or protocol["height"]
        return jsonify(config)
    return redirect(url_for("index"))

@app.route("/get_image", methods=["GET"])
def get_image():
    secret = request.args.get("secret")
    if not secret: return redirect(url_for("index"))

    ip = request.headers.get('X-Forwarded-For', request.remote_addr)
    client = Clients.get_client_by_ip(ip)
    if client and ip == client.ip and client.secret == secret:
        uploads_content = os.listdir(os.path.join("static", "uploads"))
        if len(uploads_content) == 1:
            return send_file(os.path.join("static", "uploads", uploads_content[0]), mimetype='image/png')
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
    pages = [url_for(page) for page in ("index", "dashboard", "clients", "users")]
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


# WebSocket event for testing connection
@socketio.on('connect')
def handle_connect():
    logger.debug(f"Client connected | IP: {request.remote_addr}")

@socketio.on('disconnect')
def handle_disconnect():
        logger.debug(f"Client disconnected | IP: {request.remote_addr}")

if __name__ == '__main__':
    socketio.run(app, debug=True, host="127.0.0.1", port=5000)