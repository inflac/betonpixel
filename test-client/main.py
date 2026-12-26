#!/usr/bin/python3

import sys
import socket
import requests
import time
from PIL import Image


def establish_tcp_connection(server:str, port:int):
    """Establishes a TCP connection with the given server and port."""
    reconnect_counter = 0
    while True:
        print(f"Connecting to {server}:{port}")
        try:
            sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
            sock.settimeout(3)
            sock.connect((server, port))
            print("Connection established.")
            return sock
        except Exception as e:
            print(f"Connection failed: {e}. Retrying...")
            time.sleep(3)
            reconnect_counter += 1
            if reconnect_counter == 10: return


def pixel(sock, x, y, r, g, b, a=255):
    """Sends a pixel to the server."""
    try:
        if a == 255:
            sock.send(b'PX %d %d %02x%02x%02x\n' % (x, y, r, g, b))
        else:
            sock.send(b'PX %d %d %02x%02x%02x%02x\n' % (x, y, r, g, b, a))
    except (BrokenPipeError, ConnectionResetError):
        raise ConnectionError("Connection broken. Reconnecting...")
        

def get_config(config_url):
    """Fetches the configuration from the server."""
    try:
        resp = requests.get(config_url, headers={"X-API-Token": "jLIvxqIUgle8Rhy0LUD0tHB5Z_kuRmwzhxagkdmcwZJ3GChIgNae_BneWfzTrgue_hLqbDj08ZuYJJewXCG_zw"})
        resp.raise_for_status()
        return resp.json()
    except requests.exceptions.RequestException as e:
        print(f"Failed to fetch config: {e}")
        return None


def download_image(image_url, save_path):
    """Downloads the image from the given URL."""
    try:
        response = requests.get(image_url, stream=True)
        response.raise_for_status()
        with open(save_path, 'wb') as file:
            for chunk in response.iter_content(1024):
                file.write(chunk)
        print(f"Image successfully downloaded and saved to {save_path}")
    except requests.exceptions.RequestException as e:
        print(f"Failed to download image: {e}")


def process_image(image_path):
    """Processes the image into a list of RGB(A) pixel values."""
    im = Image.open(image_path).convert('RGBA')
    _, _, w, h = im.getbbox()

    image_rgb = []
    for x in range(w):
        for y in range(h):
            r, g, b, a = im.getpixel((x, y))
            if a != 0: # Only draw visible pixels with alpha > 0
                image_rgb.append([x, y, r, g, b, a])

    return image_rgb


def main():
    base_url = sys.argv[1]
    config_url = f"{base_url}/get_config"

    last_update = None
    last_fetch_time = time.time() - 15  # Timestamp of the last fetch
    sock = None
    image_rgb = []

    while True:
        # Fetch new config every minute
        current_time = time.time()

        if current_time - last_fetch_time >= 15:
            print("Fetching new config...")

            config = get_config(config_url)
            if not config:
                print("Failed to retrieve config. Retrying...")
                time.sleep(5)  # Retry delay
                continue

            if config.get("last_update") != last_update:
                print("New update detected. Fetching new image and config...")
                last_update = config.get("last_update")
                image_server_path = config.get("image_path")
                if image_server_path:
                    filename = image_server_path.rsplit("/", maxsplit=1)[1]
                    download_image(f"{base_url}/{image_server_path}", filename)
                    image_rgb = process_image(filename)

                    # Reconnect if server or port changes
                    if not sock or sock.getpeername() != (config["server"], config["port"]):
                        if sock:
                            sock.close()
                        sock = establish_tcp_connection(config.get("server"), config.get("port"))

                    print("Starting pixelflood...")
                else:
                    print("No image configured on server.")
            else:
                print("No updates detected.")

            # Update the timestamp after fetching the config
            last_fetch_time = current_time

        # Draw the image continuously
        if image_rgb:
            print("Drawing image...")
            for px in image_rgb:
                try:
                    pixel(
                        sock,
                        px[0] + config.get("offset_x", 0),
                        px[1] + config.get("offset_y", 0),
                        px[2], px[3], px[4], px[5]
                    )
                except (ConnectionError, ConnectionResetError, TimeoutError):
                    print("Connection lost. Reconnecting...")
                    sock = establish_tcp_connection(config.get("server"), config.get("port"))

if __name__ == "__main__":
    main()
