"""
@file file_management.py
@brief This module provides functions for managing files, including sanitization, validation, uploading, and deletion.

This module supports operations like sanitizing filenames, moving files, verifying image files,
handling file uploads, and removing files from both the filesystem and the database. It includes
logging and integrates with other services like email approval requests.

Dependencies:
    - shutil: Provides functions for file operations.
    - os: Provides functions for interacting with the operating system.
    - PIL: Python Imaging Library for image processing.
    - helper: Custom helper functions for generating secure random strings,
        string sanitization, hashing, and file path management.
    - db_file_helper: Helper functions for interacting with the database regarding file operations.
    - emailhandler: Sends approval request emails for file uploads.

@author Inflac
@date 2024
"""

import os
import io
import shutil
import logging

from typing import Union
from PIL import Image


from utils import (generate_random,
                   sanitize_string)

logger = logging.getLogger()


def sanitize_filename(file_name:str) -> str:
    """
    @brief Sanitizes a filename and adds a random 8-character prefix.

    @param file_name The unsanitized filename.

    @return The sanitized filename with a random 8-character prefix added.
    """

    sanitized_filename = sanitize_string(file_name)

    # Extend the sanitized filename with random chars to avoid colissions
    sanitized_filename_extended = generate_random(length=8) + "_" + sanitized_filename
    return sanitized_filename_extended

def move_file(source:str, destination:str) -> bool:
    """
    @brief Moves a file from the source path to the destination path.

    @param source The path of the source file.
    @param destination The path of the destination file.

    @return True if the file was moved successfully, False otherwise.

    @exception FileNotFoundError Logs an error message if the source file cannot be found.
    @exception PermissionError Logs an error if the file cannot be moved due to permission issues.
    @exception OSError Logs any other errors that occur during the file move operation.
    """

    try:
        shutil.move(source, destination)
        logger.debug(f"File moved from {source} to {destination}")
        return True
    except FileNotFoundError as e:
        logger.error(f"Error: Source file '{source}' not found: {e}")
    except PermissionError as e:
        logger.error(f"Permission error while moving file '{source}': {e}")
    except OSError as e:
        logger.error(f"Error moving file '{source}': {e}")
    return False

def check_image(file) -> bool:
    """
    @brief Checks if the uploaded file is an image and has an accepted extension.

    This function verifies both the file extension and the image file's validity.

    @param file The uploaded file object.

    @return True if the file is a valid image with an accepted extension, False otherwise.

    @exception FileNotFoundError Logs an error if the image file is not found.
    @exception PIL.UnidentifiedImageError Logs an error if the file is not a recognized image.
    @exception ValueError Logs an error if the file cannot be opened.
    @exception TypeError Logs an error if the file is of the wrong type.
    """

    # Check the file extension
    if not '.' in file.filename:
        logger.info("File extension not present")
        return False
    if file.filename.rsplit('.', 1)[1].lower() not in ['jpg', 'jpeg', 'png', 'gif']:
        logger.info("File extension not accepted")
        return False

    # Check if the file is actually an image
    try:
        img = Image.open(file)
        img.verify()  # Attempt to open and verify the image file
        return True
    except (FileNotFoundError, Image.UnidentifiedImageError, ValueError, TypeError) as e:
        logger.error(f"Error while checking an image: {e}")
    return False

def sanitize_file(file, MAX_CONTENT_LENGTH:int) -> Union[io.TextIOWrapper, bool]:
    """
    @brief Sanitizes an uploaded file and checks its validity.

    This function sanitizes the filename, verifies the file size, and checks if it is a valid image.

    @param file The uploaded file object.
    @param MAX_CONTENT_LENGTH The maximum allowed content length.

    @return The sanitized file object if all checks pass, otherwise False.
    """

    if not file:
        logger.info("No file within the request")
        return False

    if not len(file.read()) <= MAX_CONTENT_LENGTH:
        logger.info(f"Uploaded file is to big: {len(file.read())}")
        return False
    file.seek(0)

    file.filename = sanitize_filename(file.filename)

    if not check_image(file):
        logger.info("Uploaded file isn't an image or the extension is not allowed")
        return False
    file.seek(0)

    return file


def safe_file(file, save_path:str) -> bool:
    """
    @brief Handles the safe upload of a file to the queue folder.

    This function ensures the filename doesn't already exist, and initiates
    the file saving process.

    @param file The file to be uploaded.
    @param save_path The path where the file will be saved.

    @return True if the file was successfully saved, False otherwise.

    @exception FileNotFoundError Logs an error if the specified file path does not exist.
    @exception IsADirectoryError Logs an error if the specified file path points to a directory.
    @exception PermissionError Logs an error if permission is denied while attempting to save the file.
    """
    try:
        file.save(save_path)
        return True
    except FileNotFoundError:
        logger.error("The specified file path does not exist")
    except IsADirectoryError:
        logger.error("The specified file path is a directory")
    except PermissionError:
        logger.error("Permission denied while attempting to save the file")

    if not delete_file(os.path.basename(save_path)):
        logger.warning("DB entry couldn't be removed for unsaved file")
    return False


def delete_file(filename:str) -> bool:
    """
    @brief Deletes a file from the filesystem and its entry from the database.

    This function attempts to remove the specified file from both the filesystem and the database.

    @param file_name The name of the file to be deleted.

    @return True if the file was successfully deleted, False otherwise.

    @exception FileNotFoundError Logs an error if the specified file does not exist.
    @exception PermissionError Logs an error if permission is denied to delete the file.
    """

    file_path = os.path.join("static", "uploads", filename)

    try:
        os.remove(file_path)
        logger.debug(f"File '{file_path}' deleted successfully.")
        return True
    except FileNotFoundError:
        logger.error(f"File '{file_path}' not found.")
    except PermissionError:
        logger.error(f"Permission denied to delete file '{file_path}'.")
    return False