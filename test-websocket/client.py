import asyncio
import websockets

async def connect_to_server():
    uri = "ws://127.0.0.1:8765/echo"  # WebSocket URL ohne SSL
    async with websockets.connect(uri) as websocket:
        # Sende eine Nachricht
        await websocket.send("Hallo, Server!")

        # Empfange die Antwort vom Server
        response = await websocket.recv()
        print(f"Antwort vom Server: {response}")

# Starte die Verbindung zum Server
asyncio.run(connect_to_server())
