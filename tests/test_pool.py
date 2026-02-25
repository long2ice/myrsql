"""Pool tests"""

import pytest

import myrsql


@pytest.mark.asyncio
async def test_create_pool(mysql_host, mysql_port, mysql_user, mysql_password, mysql_database):
    """Test pool creation"""
    pool = await myrsql.create_pool(
        host=mysql_host,
        port=mysql_port,
        user=mysql_user,
        password=mysql_password,
        database=mysql_database,
        minsize=1,
        maxsize=5,
    )
    assert pool.minsize == 1
    assert pool.maxsize == 5
    await pool.close()


@pytest.mark.asyncio
async def test_pool_acquire(mysql_host, mysql_port, mysql_user, mysql_password, mysql_database):
    """Test acquiring connection from pool"""
    pool = await myrsql.create_pool(
        host=mysql_host,
        port=mysql_port,
        user=mysql_user,
        password=mysql_password,
        database=mysql_database,
    )
    conn = await pool.acquire()
    assert not conn.closed

    cursor = conn.cursor()
    await cursor.execute("SELECT 1")
    row = cursor.fetchone()
    assert row[0] == 1

    await conn.close()
    await pool.close()


@pytest.mark.asyncio
async def test_pool_context_manager(
    mysql_host, mysql_port, mysql_user, mysql_password, mysql_database
):
    """Test pool as context manager"""
    async with await myrsql.create_pool(
        host=mysql_host,
        port=mysql_port,
        user=mysql_user,
        password=mysql_password,
        database=mysql_database,
    ) as pool:
        conn = await pool.acquire()
        cursor = conn.cursor()
        await cursor.execute("SELECT 1")
        row = cursor.fetchone()
        assert row[0] == 1
        await conn.close()
