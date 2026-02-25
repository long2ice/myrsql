"""Connection tests"""

import pytest

import myrsql


@pytest.mark.asyncio
async def test_connect(mysql_host, mysql_port, mysql_user, mysql_password, mysql_database):
    """Test basic connection"""
    conn = await myrsql.connect(
        host=mysql_host,
        port=mysql_port,
        user=mysql_user,
        password=mysql_password,
        database=mysql_database,
    )
    assert not conn.closed
    await conn.close()
    assert conn.closed


@pytest.mark.asyncio
async def test_connection_context_manager(
    mysql_host, mysql_port, mysql_user, mysql_password, mysql_database
):
    """Test connection as async context manager"""
    async with await myrsql.connect(
        host=mysql_host,
        port=mysql_port,
        user=mysql_user,
        password=mysql_password,
        database=mysql_database,
    ) as conn:
        assert not conn.closed
    assert conn.closed


@pytest.mark.asyncio
async def test_ping(mysql_host, mysql_port, mysql_user, mysql_password, mysql_database):
    """Test connection ping"""
    conn = await myrsql.connect(
        host=mysql_host,
        port=mysql_port,
        user=mysql_user,
        password=mysql_password,
        database=mysql_database,
    )
    await conn.ping()
    await conn.close()
