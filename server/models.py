import logging

from flask_sqlalchemy import SQLAlchemy
from sqlalchemy import inspect, text
from sqlalchemy.exc import SQLAlchemyError
from sqlalchemy.schema import CreateColumn
from datetime import datetime, timedelta

logger = logging.getLogger()

db = SQLAlchemy()


def commit_db_changes():
    try:
        db.session.commit()
    except SQLAlchemyError as e:
        logger.error(f"Error committing changes: {e}")
        db.session.rollback()
        return False
    return True


def add_missing_columns():
    """create_all() does not change existing tables, so add columns that are newer than the database."""
    for table in db.metadata.sorted_tables:
        existing = [column["name"] for column in inspect(db.engine).get_columns(table.name)]
        for column in table.columns:
            if column.name not in existing:
                definition = CreateColumn(column).compile(db.engine)
                db.session.execute(text(f"ALTER TABLE {table.name} ADD COLUMN {definition}"))
    db.session.commit()


class Config(db.Model):
    __tablename__ = 'config'
    id = db.Column(db.Integer, primary_key=True)
    server = db.Column(db.String(100), nullable=False)
    port = db.Column(db.Integer, nullable=False)
    offset_x = db.Column(db.Integer, nullable=False)
    offset_y = db.Column(db.Integer, nullable=False)
    draw_mode = db.Column(db.String(100), nullable=False)
    protocol = db.Column(db.String(100), nullable=False, default='tcp', server_default='tcp')
    # Empty means: use the value of the protocol
    client_limit = db.Column(db.Integer, nullable=True)   # Pixels per second and client
    canvas_width = db.Column(db.Integer, nullable=True)
    canvas_height = db.Column(db.Integer, nullable=True)
    # Size the uploaded image is scaled to, empty means: keep the aspect ratio or the original size
    image_width = db.Column(db.Integer, nullable=True)
    image_height = db.Column(db.Integer, nullable=True)
    # Empty means: use the value of the pattern
    section_mode = db.Column(db.String(20), nullable=True)
    section_size = db.Column(db.Integer, nullable=True)
    # Clients never use IPv4 for the pixels, empty means off
    ipv6_only = db.Column(db.Boolean, nullable=True)
    image_path = db.Column(db.String(150), nullable=False)
    last_update = db.Column(db.DateTime, nullable=True, default=datetime.now())

    @classmethod
    def get_instance(cls):
        """Retrieve the single configuration instance or create it if it doesn't exist."""
        instance = cls.query.first()
        if instance is None:
            instance = cls(
                server='',
                port=0,
                offset_x=0,
                offset_y=0,
                draw_mode='rows',
                image_path='',
            )
            db.session.add(instance)
            db.session.commit()
        return instance

    @classmethod
    def set_server(cls, server):
        """Update the server field."""
        config = cls.get_instance()
        config.server = server
        return commit_db_changes()

    @classmethod
    def set_port(cls, port):
        """Update the port field."""
        config = cls.get_instance()
        config.port = port
        return commit_db_changes()

    @classmethod
    def set_offset_x(cls, offset_x):
        """Update the offset_x field."""
        config = cls.get_instance()
        config.offset_x = offset_x
        return commit_db_changes()

    @classmethod
    def set_offset_y(cls, offset_y):
        """Update the offset_y field."""
        config = cls.get_instance()
        config.offset_y = offset_y
        return commit_db_changes()

    @classmethod
    def set_draw_mode(cls, draw_mode):
        """Update the draw_mode field."""
        config = cls.get_instance()
        config.draw_mode = draw_mode
        return commit_db_changes()

    @classmethod
    def set_protocol(cls, protocol):
        """Update the protocol field."""
        config = cls.get_instance()
        config.protocol = protocol
        return commit_db_changes()

    @classmethod
    def set_optional(cls, **values):
        """Update the optional fields, None means the default of the protocol or pattern."""
        config = cls.get_instance()
        for field, value in values.items():
            setattr(config, field, value)
        return commit_db_changes()

    @classmethod
    def set_image_path(cls, image_path):
        """Update the url to the image."""
        config = cls.get_instance()
        config.image_path = image_path
        return commit_db_changes()

    @classmethod
    def set_last_update(cls, last_update):
        """Update the time of the last image update."""
        config = cls.get_instance()
        config.last_update = last_update
        return commit_db_changes()

    @classmethod
    def to_dict(cls):
        """Convert the Config instance to a dictionary."""
        config = cls.get_instance()
        return {
            "server": config.server,
            "port": config.port,
            "offset_x": config.offset_x,
            "offset_y": config.offset_y,
            "draw_mode": config.draw_mode,
            "protocol": config.protocol,
            "client_limit": config.client_limit,
            "canvas_width": config.canvas_width,
            "canvas_height": config.canvas_height,
            "ipv6_only": bool(config.ipv6_only),
            "section_mode": config.section_mode,
            "section_size": config.section_size,
            "image_path": config.image_path,
            "last_update": config.last_update,
        }


class Clients(db.Model):
    __tablename__ = 'clients'
    
    id = db.Column(db.Integer, primary_key=True)
    ip = db.Column(db.String(100), unique=True, nullable=False)  # IP address (15 chars should suffice for IPv4)
    register_date = db.Column(db.DateTime, default=datetime.now)  # Register date with default to current time
    secret = db.Column(db.String(255), nullable=False)  # Secret string (max length 255)
    connection_status = db.Column(db.Boolean, nullable=False, default=False)
    connection_status_date = db.Column(db.DateTime, default=datetime.now)
    
    def __init__(self, ip, secret):
        self.ip = ip
        self.secret = secret

    # Method to add a client to the database
    @classmethod
    def add_client(cls, ip, secret):
        # Check if a client with the same IP already exists
        existing_client = cls.query.filter_by(ip=ip).first()
        
        if existing_client:
            return False
        
        new_client = cls(ip=ip, secret=secret)
        db.session.add(new_client)
        db.session.commit()
        
        return True

    @classmethod
    def remove_client(cls, ip):
        # Get client by IP
        client = cls.query.filter_by(ip=ip).first()

        # Check if the client exists
        if client:
            try:
                db.session.delete(client)  # Delete client
                db.session.commit()  # Commit the transaction
                logger.debug(f"Client with IP {ip} removed successfully.")  # Log success
                return True
            except Exception as e:
                db.session.rollback()  # Rollback on error
                logger.error(f"Error removing client with IP {ip}: {e}")  # Log the error
                return False
        else:
            logger.info(f"No client found with IP {ip}.")  # Log if client is not found
            return False

    # Method to retrieve all clients
    @classmethod
    def get_all_clients(cls):
        return cls.query.all()  # Retrieve all clients from the database

    # Optional: Method to retrieve a client by IP
    @classmethod
    def get_client_by_ip(cls, ip):
        return cls.query.filter_by(ip=ip).first()  # Get a single client by IP

    def set_connection_status(self, connection_status:bool):
        self.connection_status = connection_status
        self.connection_status_date = datetime.now()
        commit_db_changes()

    def update_connection_status_date(self):
        self.connection_status_date = datetime.now()
        commit_db_changes()

    def __repr__(self):
        return f"<Client(id={self.id}, ip={self.ip}, register_date={self.register_date}, secret={self.secret})>"



class ActiveClients(db.Model):
    """Running client programs. Several of them can use the same registered client."""
    __tablename__ = 'active_clients'
    id = db.Column(db.Integer, primary_key=True)
    ip = db.Column(db.String(100), nullable=False)
    instance = db.Column(db.String(64), nullable=False)
    last_seen = db.Column(db.DateTime, nullable=False)

    # The clients ask for the config every 15 seconds
    TIMEOUT = timedelta(seconds=60)

    @classmethod
    def check_in(cls, ip: str, instance: str) -> tuple:
        """
        Mark a client program as running and forget those that are gone.

        :return: (position of this program, number of running programs)
        """
        now = datetime.now()
        cls.query.filter(cls.last_seen < now - cls.TIMEOUT).delete()
        client = cls.query.filter_by(ip=ip, instance=instance).first()
        if client is None:
            client = cls(ip=ip, instance=instance)
            db.session.add(client)
        client.last_seen = now
        db.session.commit()

        ids = [row.id for row in cls.query.order_by(cls.id)]
        return ids.index(client.id), len(ids)


class Uploads(db.Model):
    __tablename__ = 'uploads'
    id = db.Column(db.Integer, primary_key=True)
    file_name = db.Column(db.String(100), nullable=False)
    file_path = db.Column(db.String(200), nullable=False)
    file_owner = db.Column(db.String(100), nullable=False)


class Users(db.Model):
    __tablename__ = 'users'
    id = db.Column(db.Integer, primary_key=True)
    # Empty for users from the time of the GitHub login. They can't log in anymore.
    discord_id = db.Column(db.String(20), nullable=True)
    name = db.Column(db.String(100), nullable=False)     # Only shown, empty until the first login
    admin = db.Column(db.Boolean, nullable=False, default=False)
    last_login_date = db.Column(db.DateTime, nullable=True, default=None)

    @classmethod
    def add_user(cls, discord_id: str, admin: bool = False) -> bool:
        """
        Add a new user to the users table.

        :param discord_id: The Discord ID of the user.
        :param admin: Whether the user has admin privileges.
        :return: True if the user is added successfully, False on error or if the user already exists.
        """
        if cls.get_by_discord_id(discord_id):
            logger.warning(f"User '{discord_id}' already exists in the users table.")
            return False
        db.session.add(cls(discord_id=discord_id, name='', admin=admin))
        return commit_db_changes()

    @classmethod
    def remove_user(cls, user_id: int) -> bool:
        """
        Remove a user from the users table.

        :param user_id: The id of the table row, not the Discord ID.
        :return: True if the user was successfully removed, False otherwise.
        """
        user = cls.query.filter_by(id=user_id).first()
        if not user:
            logger.warning(f"User {user_id} not found in the users table.")
            return False
        db.session.delete(user)
        return commit_db_changes()

    @classmethod
    def get_by_discord_id(cls, discord_id: str):
        """Return the user with the Discord ID, None if there is none."""
        return cls.query.filter_by(discord_id=discord_id).first() if discord_id else None

    @classmethod
    def get_all_users(cls) -> list:
        """
        Retrieve all users from the users table.

        This method queries the database to fetch all user records 
        and returns them as a list of `Users` objects.

        :return: A list of Users objects if records are found, an empty list otherwise.
        """
        try:
            users = db.session.query(cls).all()
            if users:
                logger.debug(f"Retrieved {len(users)} user(s) from the users table.")
            else:
                logger.debug("No users found in the users table.")
            return users
        except SQLAlchemyError as e:
            logger.error(f"An error occurred while retrieving users from the users table: {e}")
            return []
        
    def set_login(self, name: str):
        """Remember the current name and the time of the login."""
        self.name = name
        self.last_login_date = datetime.now()
        commit_db_changes()