"""Transaction tests"""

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
async def test_transaction_commit(conn):
    """Test transaction commit"""
    await conn.begin()
    cursor = conn.cursor()
    await cursor.execute("SELECT 1")
    await conn.commit()


@pytest.mark.asyncio
async def test_transaction_rollback(conn):
    """Test transaction rollback"""
    await conn.begin()
    cursor = conn.cursor()
    await cursor.execute("SELECT 1")
    await conn.rollback()
