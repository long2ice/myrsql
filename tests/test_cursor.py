"""Cursor tests"""

import pytest

import myrsql


@pytest.fixture
async def conn(mysql_host, mysql_port, mysql_user, mysql_password, mysql_database):
    """Create a connection for testing"""
    connection = await myrsql.connect(
        host=mysql_host,
        port=mysql_port,
        user=mysql_user,
        password=mysql_password,
        database=mysql_database,
    )
    yield connection
    await connection.close()


@pytest.mark.asyncio
async def test_cursor_select(conn):
    """Test basic SELECT query"""
    cursor = conn.cursor()
    await cursor.execute("SELECT 1 AS num, 'hello' AS greeting")
    row = cursor.fetchone()
    assert row is not None
    assert row[0] == 1
    assert row[1] == "hello"


@pytest.mark.asyncio
async def test_cursor_fetchall(conn):
    """Test fetchall"""
    cursor = conn.cursor()
    await cursor.execute("SELECT 1 UNION SELECT 2 UNION SELECT 3")
    rows = cursor.fetchall()
    assert len(rows) == 3


@pytest.mark.asyncio
async def test_cursor_fetchmany(conn):
    """Test fetchmany"""
    cursor = conn.cursor()
    await cursor.execute("SELECT 1 UNION SELECT 2 UNION SELECT 3")
    rows = cursor.fetchmany(2)
    assert len(rows) == 2
    rows = cursor.fetchmany(2)
    assert len(rows) == 1


@pytest.mark.asyncio
async def test_dict_cursor(conn):
    """Test DictCursor"""
    cursor = conn.cursor("DictCursor")
    await cursor.execute("SELECT 1 AS num, 'hello' AS greeting")
    row = cursor.fetchone()
    assert row is not None
    assert row["num"] == 1
    assert row["greeting"] == "hello"


@pytest.mark.asyncio
async def test_cursor_with_params(conn):
    """Test parameterized query"""
    cursor = conn.cursor()
    await cursor.execute("SELECT %s AS num, %s AS text", [42, "test"])
    row = cursor.fetchone()
    assert row is not None
    assert row[0] == 42  # Binary protocol returns proper types
    assert row[1] == "test"


@pytest.mark.asyncio
async def test_cursor_iterator(conn):
    """Test cursor as iterator"""
    cursor = conn.cursor()
    await cursor.execute("SELECT 1 UNION SELECT 2 UNION SELECT 3")
    count = 0
    for row in cursor:
        count += 1
        assert row is not None
    assert count == 3


@pytest.mark.asyncio
async def test_cursor_description(conn):
    """Test cursor description"""
    cursor = conn.cursor()
    await cursor.execute("SELECT 1 AS num, 'hello' AS greeting")
    desc = cursor.description
    assert desc is not None
    assert len(desc) == 2
    assert desc[0][0] == "num"
    assert desc[1][0] == "greeting"
