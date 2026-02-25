"""
Run all benchmarks and generate a comprehensive report.
"""
import sys
from rich.console import Console
from rich.table import Table

from benchmark.setup import setup_database, cleanup_database
from benchmark import large_resultset, concurrent, pool, batch_insert


def create_summary_table(all_results):
    """Create a summary table of all benchmark results"""
    console = Console()

    table = Table(title="Benchmark Summary", show_header=True, header_style="bold cyan")
    table.add_column("Test", style="yellow", width=30)
    table.add_column("Winner", style="green", width=15)
    table.add_column("myrsql Rank", style="cyan", width=15)
    table.add_column("myrsql vs Best", style="magenta", width=18)

    myrsql_wins = 0
    total_tests = len(all_results)

    for test_name, results in all_results.items():
        winner = results[0][0]
        winner_time = results[0][1]

        myrsql_rank = None
        myrsql_time = None
        for idx, (name, time_val) in enumerate(results, 1):
            if name == "myrsql":
                myrsql_rank = idx
                myrsql_time = time_val
                break

        if myrsql_rank:
            if winner == "myrsql":
                myrsql_wins += 1
                rank_str = f"🏆 #{myrsql_rank}"
                diff_str = "WINNER"
            else:
                rank_str = f"#{myrsql_rank}/{len(results)}"
                diff_pct = ((myrsql_time - winner_time) / winner_time * 100)
                diff_str = f"+{diff_pct:.1f}% slower"
        else:
            rank_str = "N/A"
            diff_str = "N/A"

        table.add_row(test_name, winner, rank_str, diff_str)

    console.print("\n")
    console.print(table)
    console.print(f"\n[bold]myrsql wins: {myrsql_wins}/{total_tests} tests[/bold]")
    console.print()

    return myrsql_wins, total_tests


def main():
    console = Console()

    console.print("\n[bold cyan]" + "="*70 + "[/bold cyan]")
    console.print("[bold cyan]  myrsql Performance Benchmark Suite[/bold cyan]")
    console.print("[bold cyan]" + "="*70 + "[/bold cyan]\n")

    # Setup database
    console.print("[yellow]Setting up database and test data...[/yellow]")
    try:
        setup_database()
    except Exception as e:
        console.print(f"[red]Error setting up database: {e}[/red]")
        console.print("[yellow]Make sure MySQL is running and accessible.[/yellow]")
        return 1

    all_results = {}

    try:
        # Run all benchmarks
        console.print("\n[bold green]Running benchmarks...[/bold green]")

        all_results["Large Result Set"] = large_resultset.run_benchmark()
        all_results["Concurrent Queries"] = concurrent.run_benchmark()
        all_results["Connection Pool"] = pool.run_benchmark()
        all_results["Batch Insert"] = batch_insert.run_benchmark()

        # Generate summary
        console.print("\n[bold cyan]" + "="*70 + "[/bold cyan]")
        console.print("[bold cyan]                         Final Summary[/bold cyan]")
        console.print("[bold cyan]" + "="*70 + "[/bold cyan]")

        myrsql_wins, total_tests = create_summary_table(all_results)

        # Performance insights
        console.print("\n[bold yellow]Key Insights:[/bold yellow]")
        console.print("  • Large Result Set: Tests data processing & parsing efficiency")
        console.print("  • Concurrent Queries: Shows async advantage (each query gets its own connection)")
        console.print("  • Connection Pool: Tests connection management under concurrent load")
        console.print("  • Batch Insert: Tests bulk operation efficiency via executemany()")

        if myrsql_wins >= total_tests * 0.5:
            console.print(f"\n[bold green]✓ myrsql performs excellently ({myrsql_wins}/{total_tests} wins)![/bold green]")
        else:
            console.print(f"\n[bold yellow]○ myrsql wins {myrsql_wins}/{total_tests} tests[/bold yellow]")

    finally:
        # Cleanup
        console.print("\n[yellow]Cleaning up...[/yellow]")
        cleanup_database()

    console.print("\n[bold green]Benchmark complete![/bold green]\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
