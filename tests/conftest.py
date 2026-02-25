"""Pytest configuration and fixtures"""

import os

import pytest


@pytest.fixture
def mysql_host() -> str:
    return os.getenv("MYSQL_HOST", "localhost")


@pytest.fixture
def mysql_port() -> int:
    return int(os.getenv("MYSQL_PORT", "3306"))


@pytest.fixture
def mysql_user() -> str:
    return os.getenv("MYSQL_USER", "root")


@pytest.fixture
def mysql_password() -> str:
    return os.getenv("MYSQL_PASSWORD", "")


@pytest.fixture
def mysql_database() -> str:
    return os.getenv("MYSQL_DATABASE", "test")
