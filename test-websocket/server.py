from flask import Flask, render_template, request, jsonify
from flask_socketio import SocketIO, emit
from flask_cors import CORS  # Importiere CORS
import os

app = Flask(__name__)

# Konfiguriere CORS für SocketIO und den normalen Flask-Server
socketio = SocketIO(app, cors_allowed_origins="*")  # Erlaube CORS für alle Ursprünge

# Aktivieren von CORS für alle Routen, auch für statische Dateien
CORS(app, resources={r"/*": {"origins": "*"}})

@app.route('/')
def index():
    return render_template('index.html')

@app.route('/upload', methods=['POST'])
def upload_image():
    if 'file' not in request.files:
        return jsonify({'error': 'No file uploaded'}), 400
    file = request.files['file']
    if file.filename == '':
        return jsonify({'error': 'No file selected'}), 400

    filename = 'uploaded_image.png'
    file_path = os.path.join('static/uploads', filename)
    file.save(file_path)

    # Sende ein Event an alle verbundenen Clients, dass das Bild aktualisiert wurde
    socketio.emit('image_update', {'image_url': f'/static/uploads/{filename}'})

    return jsonify({'message': 'Image uploaded successfully'})

@socketio.on('connect')
def handle_connect():
    print(f"Client {request.sid} connected")

@socketio.on('disconnect')
def handle_disconnect():
    print(f"Client {request.sid} disconnected")

if __name__ == '__main__':
    socketio.run(app, debug=True)
