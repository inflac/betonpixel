"""
The uploaded original is kept in the instance folder, which is not public. The upload folder
only contains the image the clients draw: the original or a scaled version of it.
"""

import logging
import os
import shutil

from PIL import Image

logger = logging.getLogger()

MAX_SIDE = 8192


def _single_file(folder: str, prefix: str = ""):
    """Return the path of the first file in the folder that starts with the prefix, None if there is none."""
    if not os.path.isdir(folder):
        return None
    files = sorted(f for f in os.listdir(folder) if f.startswith(prefix) and not f.startswith("."))
    return os.path.join(folder, files[0]) if files else None


def _size(path):
    if path is None:
        return None
    try:
        with Image.open(path) as img:
            return img.size
    except (OSError, ValueError, Image.DecompressionBombError) as e:
        logger.error(f"Can't read the size of '{path}': {e}")
        return None


def original_path(instance_folder: str, extension: str) -> str:
    """Remove the old original and return the path for a new one."""
    os.makedirs(instance_folder, exist_ok=True)
    while old := _single_file(instance_folder, "original."):
        os.remove(old)
    return os.path.join(instance_folder, "original" + extension)


def target_size(original: tuple, width, height) -> tuple:
    """Size to scale to. If only one side is given, the aspect ratio is kept."""
    if width and height:
        return width, height
    if width:
        return width, max(1, round(original[1] * width / original[0]))
    if height:
        return max(1, round(original[0] * height / original[1])), height
    return original


def render(instance_folder: str, upload_folder: str, width, height):
    """
    Write the image for the clients in the given size, None means the size of the original.

    :return: Path of the image, None on error or if there is no image. The old image is kept then.
    """
    original = _single_file(instance_folder, "original.")
    if original is None:
        # Nothing was uploaded yet: use the image that comes with the project
        current = _single_file(upload_folder)
        if current is None:
            return None
        original = original_path(instance_folder, os.path.splitext(current)[1])
        shutil.copyfile(current, original)

    extension = os.path.splitext(original)[1]
    temporary = os.path.join(instance_folder, "scaled.tmp")
    try:
        with Image.open(original) as img:
            size = target_size(img.size, width, height)
            if size == img.size:
                shutil.copyfile(original, temporary)
            elif max(size) > MAX_SIDE:
                logger.error(f"Image size {size} is too big")
                return None
            else:
                img.convert("RGBA").resize(size, Image.Resampling.LANCZOS).save(temporary, format="PNG")
                extension = ".png"
    except (OSError, ValueError, Image.DecompressionBombError) as e:
        logger.error(f"Error while scaling the image: {e}")
        return None

    while old := _single_file(upload_folder):
        os.remove(old)
    path = os.path.join(upload_folder, "pixelimg" + extension)
    shutil.move(temporary, path)
    return path


def image_name(upload_folder: str):
    """File name of the image the clients draw, None if there is no image."""
    path = _single_file(upload_folder)
    return path and os.path.basename(path)


def image_info(instance_folder: str, upload_folder: str) -> dict:
    """Sizes of the image the clients draw and of the original, None if there is no image."""
    size = _size(_single_file(upload_folder))
    original = _size(_single_file(instance_folder, "original.")) or size
    return {
        "width": size and size[0],
        "height": size and size[1],
        "original_width": original and original[0],
        "original_height": original and original[1],
    }
